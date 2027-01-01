import json
import re
from collections import Counter
from hashlib import sha256
from html import escape
from pathlib import Path

root = Path(__file__).resolve().parents[1]
catalog = json.loads((root / 'test-results/site-catalog.json').read_text(encoding='utf-8'))
desktop = json.loads((root / 'src/widgets/catalog-data.json').read_text(encoding='utf-8'))
mobile = json.loads((root / 'android/app/src/main/assets/mobile.json').read_text(encoding='utf-8'))
mobile_widgets = {item['key'] for item in mobile['catalog']}
repository = 'https://github.com/mr-lexus/Ovelair'
pages = 'https://mr-lexus.github.io/Ovelair/'
candidate = json.loads((root / 'package.json').read_text(encoding='utf-8'))['version']
published = json.loads((root / 'scripts/published.json').read_text(encoding='utf-8'))
version = published['version']
release = f'{repository}/releases/tag/v{version}'
assets = f'{repository}/releases/download/v{version}'
download = f"{assets}/{published['windows']}"
gradle = (root / 'android/app/build.gradle.kts').read_text(encoding='utf-8')
mobile_version = re.search(r'^\s*versionName\s*=\s*"([^"]+)"', gradle, re.MULTILINE).group(1)
apk = f"{assets}/Ovelair-Mobile-{published['mobile']}.apk"
showcase = ('dash-apex', 'dash-orbit', 'dash-strada')
first_widgets = ('dash-vector', 'leaderboard', 'radar', 'dash-strategy', 'weather-pro', 'lap-history',
                 'dash-duel-pro', 'dash-qualifying-pro', 'dash-conditions', 'dash-race-pro',
                 'understeer', 'dash-apex', 'map', 'inputs',
                 'dash-orbit', 'dash-strada', 'dash-pulse', 'dash-prism', 'dash-duel', 'dash-stint', 'dash-thermal')


def asset(name):
    revision = sha256((root / 'docs' / name).read_text(encoding='utf-8').encode()).hexdigest()[:12]
    return f'{name}?v={revision}'


def render(lang):
    t = json.loads((root / f'scripts/site-{lang}.json').read_text(encoding='utf-8'))
    prefix = '../' if lang == 'ru' else './'
    canonical = pages + ('ru/' if lang == 'ru' else '')
    entries = catalog[lang]
    if [item['key'] for item in entries] != [item['key'] for item in desktop]:
        raise ValueError(f'Stale {lang} catalog. Run node scripts/capture-site.mjs first.')
    counts = Counter(item['category'] for item in entries)
    categories = {item['category']: item['categoryName'] for item in entries}
    categories = {'': t['all'], 'Панели': categories['Панели'], **categories}
    counts[''] = len(entries)
    filters = ''.join(
        f'<button type="button" aria-pressed="{str(not key).lower()}" data-filter="{escape(key)}">'
        f'{escape(name)} <span>{counts[key]}</span></button>'
        for key, name in categories.items()
    )

    def media(stem):
        for extension in ('mp4', 'jpg'):
            path = root / 'docs' / f'media/{stem}.{extension}'
            if not path.is_file() or not path.stat().st_size:
                raise FileNotFoundError(f'{stem}.{extension}')
        return prefix + 'media/' + stem

    def player(src, title, hero=False):
        size = 'width="1080" height="544" fetchpriority="high"' if hero else 'width="400" height="232" loading="lazy"'
        return f'''<button class="player" type="button" disabled aria-pressed="false" aria-label="{t['animate']} · {title}">
          <img src="{src}.jpg" {size} alt="" decoding="async">
          <video data-src="{src}.mp4" muted loop playsinline preload="none" aria-hidden="true"></video>
          <span class="play-icon" aria-hidden="true"></span>
        </button>'''

    by_key = {entry['key']: entry for entry in entries}
    phone_steps = ''.join(f'<li><h3>{escape(h)}</h3><p>{escape(body)}</p></li>' for h, body in t['mobileSteps'])
    phone_faq = ''.join(f'<details><summary>{escape(q)}</summary><p>{escape(a)}</p></details>' for q, a in t['mobileQuestions'])
    preview_note = f"        <p class='release-note'>{t['previewLabel']}</p>\n" if candidate != version else ''
    mobile_preview = '' if mobile_version == published['mobile'] else t['previewVersion'] + ' '
    hero_buttons = ''.join(
        f'<button type="button" aria-pressed="{str(i == 0).lower()}" data-panel="{media(lang + "-" + key)}" '
        f'data-ac="{media(lang + "-ac-" + key)}">'
        f'{escape(by_key[key]["title"])}</button>'
        for i, key in enumerate(showcase)
    )
    cards = []
    priority = {key: rank for rank, key in enumerate(first_widgets)}
    for entry in sorted(entries, key=lambda widget: priority.get(widget['key'], len(priority))):
        key = entry['key']
        src = media(f'widgets/{lang}-{key}')
        ac = media(f'widgets/{lang}-ac-{key}') if entry['acClip'] else ''
        title = escape(entry['title'])
        description = escape(entry['description'])
        ac_text = ''
        if title != escape(entry['acTitle']) or description != escape(entry['acDescription']):
            ac_text = f''' data-ac-title="{escape(entry['acTitle'])}" data-ac-description="{escape(entry['acDescription'])}"'''
        badge = f'<span class="pages">{t["pages"]}</span>' if entry['cockpit'] else ''
        if key not in mobile_widgets:
            badge = '<span class="pages">Windows</span>'
        cards.append(f'''<li class="widget" data-key="{key}" data-category="{escape(entry['category'])}" data-ac="{ac}"{ac_text}>
        {player(src, title)}
        <div class="widget-text">{badge}<h3>{title}</h3><p>{description}</p></div>
      </li>''')
    steps = ''.join(f'<li><h3>{escape(heading)}</h3><p>{escape(body)}</p></li>' for heading, body in t['steps'])
    faq = ''.join(f'<details><summary>{escape(q)}</summary><p>{escape(a)}</p></details>' for q, a in t['faq'])
    return f'''<!doctype html>
<html lang="{lang}">
<head>
  <meta charset="utf-8">
  <meta name="viewport" content="width=device-width, initial-scale=1">
  <title>Ovelair · {t['label']}</title>
  <meta name="description" content="{t['lead']}">
  <meta name="theme-color" content="#0b0d10">
  <meta property="og:title" content="Ovelair · {t['label']}">
  <meta property="og:image" content="{pages}media/{lang}-workspace.jpg">
  <meta property="og:url" content="{canonical}">
  <link rel="canonical" href="{canonical}">
  <link rel="alternate" hreflang="en" href="{pages}">
  <link rel="alternate" hreflang="ru" href="{pages}ru/">
  <link rel="icon" href="{prefix}media/mark.png">
  <link rel="stylesheet" href="{prefix}{asset('site.css')}">
  <script type="module" src="{prefix}{asset('catalog.js')}"></script>
</head>
<body data-action="{t['animate']}">
  <header id="top"><div class="wrap bar">
    <a class="wordmark" href="./"><img src="{prefix}media/mark.png" width="36" height="36" alt="">Ovelair</a>
    <nav aria-label="{t['nav']}">
      <a href="#widgets">{t['library']}</a><a href="#start">{t['help']}</a><a href="#android">Android</a><a class="repo" href="{repository}">GitHub ↗</a>
      <a class="lang" href="{t['other']}" hreflang="{t['language'].lower()}">{t['language']}</a>
    </nav>
  </div></header>
  <main>
    <section class="hero"><div class="wrap hero-grid">
      <div class="intro">
        <p class="kicker">{t['eyebrow']}</p><h1>Ovelair</h1>
        <p class="lead">{t['lead']}</p>
        <div class="downloads">
          <a class="download windows" href="{download}" aria-label="{t['download']} Windows x64"><svg width="20" height="20" aria-hidden="true" viewBox="0 0 20 20" fill="currentColor"><path d="M1 1h8.4v8.4H1zm9.6 0H19v8.4h-8.4zM1 10.6h8.4V19H1zm9.6 0H19V19h-8.4z"/></svg><span><small>{t['download']}</small>Windows x64</span></a>
          <a class="download android" href="{apk}" aria-label="{t['download']} Android APK"><svg width="20" height="22" aria-hidden="true" viewBox="0 0 20 24" fill="none" stroke="currentColor" stroke-width="2"><rect x="3" y="1" width="14" height="22" rx="3"/><path d="M8 19h4"/></svg><span><small>{t['download']}</small>Android APK</span></a>
        </div>
{preview_note}        <div class="release">{t['free']} · <a href="{release}" title="{t['release']}">v{version} ↗</a> · <a href="{assets}/SHA256SUMS.txt">SHA-256</a></div>
      </div>
      <div class="showcase">
        <div class="demo-label"><span>{t['demo']}</span>
          <div class="demo-games" role="group" aria-label="{t['game']}" hidden>
            <button type="button" data-game="ac" aria-label="Assetto Corsa" aria-pressed="false">AC</button>
            <button type="button" data-game="acc" aria-label="Assetto Corsa Competizione" aria-pressed="true">ACC</button>
          </div>
        </div>
        {player(media(lang + '-dash-apex'), escape(by_key['dash-apex']['title']), True)}
        <div class="panel-switch" role="group" aria-label="{t['select']}" hidden>{hero_buttons}</div>
      </div>
    </div></section>
    <section id="widgets" class="wrap library">
      <div class="heading"><h2>{t['library']} <output id="widget-count" aria-live="polite">{len(entries)}</output></h2>
        <div class="games" role="group" aria-label="{t['game']}" hidden>
          <button type="button" data-game="ac" aria-pressed="false">Assetto Corsa</button>
          <button type="button" data-game="acc" aria-pressed="true"><span>Assetto Corsa </span>Competizione</button>
        </div>
      </div>
      <div class="filters" hidden>
        <div class="tools">
          <p class="hint"><span>{t['hint']}</span><span>{t['tap']}</span></p>
          <label class="search"><svg width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" aria-hidden="true"><circle cx="10" cy="10" r="7"/><path d="m15 15 6 6"/></svg>
          <input type="search" id="widget-search" placeholder="{t['search']}" aria-label="{t['search']}" autocomplete="off"></label>
        </div>
        <div class="categories" role="group" aria-label="{t['category']}">{filters}</div>
      </div>
      <div id="empty-results" hidden><p>{t['empty']}</p><button id="reset-filters">{t['reset']}</button></div>
      <ul id="widget-list">{chr(10).join(cards)}</ul>
      <a class="back" href="#widgets">↑ {t['library']}</a>
    </section>
    <section id="start"><div class="wrap">
      <h2>{t['start']}</h2>
      <div class="setup">
        <ol class="steps">{steps}</ol>
        <a href="{prefix}media/{lang}-workspace.jpg"><img src="{prefix}media/{lang}-workspace.jpg" width="1120" height="750" alt="{t['preview']}" loading="lazy"></a>
      </div>
      <aside><h3>{t['plugin']}</h3><p>{t['pluginText']}</p>
        <a href="{repository}/tree/main/assetto-corsa/apps/python/Ovelair">{t['pluginLink']} ↗</a></aside>
      <section id="android" class="phone-section">
        <p class="kicker">Ovelair Mobile &nbsp; / &nbsp; Android 8+ &nbsp; / &nbsp; <span>{mobile_preview}v{mobile_version}</span></p>
        <h2>{t['mobileTitle']}</h2>
        <div class="phone-grid">
          <div class="phone-intro">
            <p>{t['mobile'].format(count=len(mobile_widgets))}</p>
            <div class="phone-links"><a href="{apk}">{t['download']} APK · {published['mobile']} ↓</a>
              <a href="{repository}/blob/main/docs/android.md">{t['mobileGuide']} ↗</a></div>
          </div>
          <div class="phone-demo">
            <button type="button" class="phone-screen" aria-label="{t['mobileDemo']}" aria-pressed="false">
              <img src="{prefix}media/{lang}-mobile.png" width="1280" height="720" alt="{t['mobilePreview']}" loading="lazy">
              <video muted loop playsinline preload="none" aria-hidden="true"></video>
              <strong>▶ &nbsp; {t['mobileDemo']}</strong>
            </button>
            <div class="phone-switch">
              <button type="button" data-step="-1" aria-label="{t['mobilePrev']}">‹</button>
              <span aria-live="polite">Ovelair Mobile · {len(mobile_widgets)}</span>
              <button type="button" data-step="1" aria-label="{t['mobileNext']}">›</button>
            </div>
            <p>{t['mobileHint']}</p>
          </div>
        </div>
        <ol class="phone-steps">{phone_steps}</ol>
        <div class="phone-answers">{phone_faq}</div>
      </section>
      <div class="faq"><div><h2>{t['faqTitle']}</h2><a href="{repository}#readme">{t['guide']} ↗</a></div><div>{faq}</div></div>
    </div></section>
  </main>
  <footer><div class="wrap bar"><a class="wordmark" href="#top"><img src="{prefix}media/mark.png" width="32" height="32" alt="">Ovelair</a>
    <nav aria-label="{t['project']}"><a href="{repository}/issues">{t['issues']}</a>
    <a href="{repository}">GitHub</a><a href="{repository}/blob/main/LICENSE">Apache-2.0</a></nav>
  </div></footer>
</body>
</html>
'''


for language, path in [('en', 'docs/index.html'), ('ru', 'docs/ru/index.html')]:
    (root / path).write_text(render(language), encoding='utf-8')
