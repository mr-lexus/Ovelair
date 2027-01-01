import { spawn, type ChildProcessWithoutNullStreams } from 'node:child_process'
import { createInterface } from 'node:readline'
import type { Plugin } from 'vite'

// Vite owns this worker only in development. Installed apps call Tauri directly.
export function previewServer(): Plugin {
  let restart: (() => void) | undefined
  return {
    name: 'rust-hud-preview',
    handleHotUpdate({ file, server }) {
      const path = file.replaceAll('\\', '/')
      if (path.includes('/src-tauri/src/hud/') || path.endsWith('/catalog-data.json') || path.endsWith('/appearance.json') || path.endsWith('/locales.en.json')) {
        restart?.()
        server.ws.send({ type: 'full-reload' })
        return []
      }
    },
    configureServer(server) {
      let worker: ChildProcessWithoutNullStreams | undefined
      function start() {
        const process = spawn('cargo', ['run', ...(globalThis.process.env.OVE_PREVIEW_RELEASE ? ['--release'] : []), '--quiet', '--manifest-path', 'src-tauri/Cargo.toml', '--example', 'hud-preview'], {
          stdio: 'pipe', windowsHide: true,
        })
        worker = process
        const queue: Array<{ resolve: (value: string) => void; reject: (error: Error) => void }> = []
        const lines = createInterface({ input: process.stdout })
        lines.on('line', line => queue.shift()?.resolve(line))
        process.stderr.on('data', data => server.config.logger.info(data.toString().trimEnd()))
        const fail = (error: Error) => {
          if (worker === process) worker = undefined
          for (const waiting of queue.splice(0)) waiting.reject(error)
        }
        process.once('error', fail)
        process.once('close', code => fail(new Error('HUD preview worker exited: ' + code)))
        process.stdin.on('error', fail)
        return (json: string) => new Promise<string>((resolve, reject) => {
          queue.push({ resolve, reject })
          process.stdin.write(json + '\n')
        })
      }
      let submit: ReturnType<typeof start>
      restart = () => { worker?.stdin.end(); worker = undefined }
      server.httpServer?.once('close', restart)
      server.middlewares.use('/__hud_preview', async (req, res) => {
        if (req.method !== 'POST' || req.headers['content-type'] !== 'application/json' ||
            (req.headers.origin && req.headers.origin !== 'http://' + req.headers.host &&
              req.headers.origin !== 'https://' + req.headers.host)) {
          res.statusCode = 403
          return res.end()
        }
        try {
          const chunks: Buffer[] = []
          let length = 0
          for await (const chunk of req) {
            length += chunk.length
            if (length > 4_000_000) throw Error('Preview request too large')
            chunks.push(chunk)
          }
          if (!worker) submit = start()
          const json = JSON.stringify(JSON.parse(Buffer.concat(chunks).toString('utf8')))
          const result = JSON.parse(await submit(json))
          if (result.Err) throw Error(result.Err)
          res.setHeader('content-type', 'application/json')
          res.end(JSON.stringify(result.Ok))
        } catch (error) {
          res.statusCode = 400
          res.end(String(error))
        }
      })
    },
  }
}
