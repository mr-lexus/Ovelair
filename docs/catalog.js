const search = document.querySelector('#widget-search')
const count = document.querySelector('#widget-count')
const empty = document.querySelector('#empty-results')
const hover = matchMedia('(any-hover: hover)')
const reducedMotion = matchMedia('(prefers-reduced-motion: reduce)')
let active = null
let attempt = 0

function stop() {
  if (!active) return
  const { button, video } = active
  active = null
  button.classList.remove('is-playing')
  button.setAttribute('aria-pressed', 'false')
  video.pause()
  if (video.readyState > 0) video.currentTime = 0
}

async function play(preview, loop = true) {
  if (active === preview) return
  stop()
  active = preview
  const request = ++attempt
  const { button, video } = preview
  button.setAttribute('aria-pressed', 'true')
  video.src ||= video.dataset.src
  video.muted = true
  video.loop = loop
  try {
    await video.play()
    if (active === preview && request === attempt) button.classList.add('is-playing')
  } catch {
    if (active !== preview || request !== attempt) return
    stop()
    video.removeAttribute('src')
    video.load()
  }
}

const observer = new IntersectionObserver((entries) => {
  if (entries.some(({ target, isIntersecting }) => target === active?.button && !isIntersecting)) stop()
})

function player(card) {
  const button = card.querySelector('.player')
  const video = button.querySelector('video')
  const image = button.querySelector('img')
  const preview = { card, button, video }
  button.disabled = false
  const area = card.classList.contains('widget') ? card : button
  function stopPreview() {
    if (active === preview) stop()
  }
  area.addEventListener('pointerenter', (event) => {
    if (event.pointerType === 'mouse' && hover.matches) void play(preview, !reducedMotion.matches)
  })
  area.addEventListener('pointerleave', (event) => {
    if (event.pointerType === 'mouse' && hover.matches) stopPreview()
  })
  button.addEventListener('click', () => {
    if (active === preview) stop()
    else void play(preview)
  })
  button.addEventListener('blur', stopPreview)
  video.addEventListener('ended', stopPreview)
  observer.observe(button)
  return (src, title) => {
    button.setAttribute('aria-label', document.body.dataset.action + ' · ' + title)
    if (!src || video.dataset.src === src + '.mp4') return
    stopPreview()
    image.src = src + '.jpg'
    video.dataset.src = src + '.mp4'
    video.removeAttribute('src')
    video.load()
  }
}

function buttons(selector, select) {
  const group = document.querySelector(selector)
  const options = group.querySelectorAll('button')
  for (const option of options) {
    option.addEventListener('click', () => {
      for (const item of options) item.setAttribute('aria-pressed', String(item === option))
      select(option)
    })
  }
  group.hidden = false
}

const normalize = (value) => value.toLocaleLowerCase(document.documentElement.lang).replaceAll('ё', 'е')
const cards = [...document.querySelectorAll('.widget')].map(card => {
  const update = player(card)
  const heading = card.querySelector('h3')
  const paragraph = card.querySelector('p')
  const title = heading.textContent
  const description = paragraph.textContent
  const source = card.querySelector('video').dataset.src.slice(0, -4)
  return {
    card,
    setGame(ac) {
      heading.textContent = ac && card.dataset.acTitle || title
      paragraph.textContent = ac && card.dataset.acDescription || description
      update(ac && card.dataset.ac || source, heading.textContent)
      this.text = normalize([heading.textContent, paragraph.textContent, card.dataset.key].join(' '))
    },
  }
})

let category = ''
function filter() {
  const query = normalize(search.value.trim()).split(/\s+/)
  let amount = 0
  for (const { card, text } of cards) {
    card.hidden = (category !== '' && card.dataset.category !== category) ||
      !query.every(word => text.includes(word))
    if (!card.hidden) amount++
  }
  if (active?.card.hidden) stop()
  count.value = String(amount)
  empty.hidden = amount !== 0
}

const panel = player(document.querySelector('.showcase'))
let selected = document.querySelector('[data-panel]')
let originalAc = false
function showPanel(option) {
  selected = option
  panel(originalAc ? option.dataset.ac : option.dataset.panel, option.textContent)
}

function game(ac) {
  stop()
  originalAc = ac
  for (const button of document.querySelectorAll('[data-game]')) {
    button.setAttribute('aria-pressed', String(button.dataset.game === (ac ? 'ac' : 'acc')))
  }
  showPanel(selected)
  for (const card of cards) card.setGame(ac)
  filter()
}

buttons('.panel-switch', showPanel)
buttons('.demo-games', button => game(button.dataset.game === 'ac'))
buttons('.games', button => game(button.dataset.game === 'ac'))
buttons('.categories', button => {
  category = button.dataset.filter
  filter()
})
document.addEventListener('visibilitychange', () => { if (document.hidden) stop() })
document.addEventListener('keydown', event => { if (event.key === 'Escape') stop() })
reducedMotion.addEventListener('change', () => { if (reducedMotion.matches) stop() })
search.addEventListener('input', filter)
document.querySelector('#reset-filters').addEventListener('click', () => {
  search.value = ''
  document.querySelector('[data-filter=""]').click()
  search.focus()
})
game(false)
document.querySelector('.filters').hidden = false
const back = document.querySelector('.back')
const list = document.querySelector('#widget-list')
function updateBackLink() {
  back.classList.toggle('floating', list.getBoundingClientRect().top < 0)
}
window.addEventListener('scroll', updateBackLink, { passive: true })
updateBackLink()
