# Ovelair 0.7.0-beta.1 · Mobile 0.3.0-beta.1

В каталоге 48 новых виджетов. На Android появились демо со свайпами, ручной лимит FPS и рамки ABS и TC для всех панелей. В Windows доступен поиск по справке. Обе платформы поддерживают обновления из приложения.

Explore 48 new widgets, swipe through the Android demo, set a custom frame limit and enable ABS and TC borders on every dashboard. Windows adds searchable help. Both apps now support in-app updates.

## Установка и обновления

**Установите эту бету вручную.** Предыдущий выпуск ещё не умеет скачивать обновления. В дальнейшем обе программы будут проверять канал Beta. В настройках можно выбрать стабильный канал.

- **Windows x64** · Завершите Ovelair через трей и запустите [установщик](https://github.com/mr-lexus/Ovelair/releases/download/v0.7.0-beta.1/Ovelair-Windows-0.7.0-beta.1-x64-setup.exe). Для редактора нужен WebView2. Установщик без Authenticode. Перед запуском сверьте [SHA-256](https://github.com/mr-lexus/Ovelair/releases/download/v0.7.0-beta.1/SHA256SUMS.txt). Файл `.sig` используется встроенным механизмом обновлений.
- **Android 8+** · Установите [APK](https://github.com/mr-lexus/Ovelair/releases/download/v0.7.0-beta.1/Ovelair-Mobile-0.3.0-beta.1.apk) поверх публичной версии 0.2.0. Подтвердите установку в Android. Если у вас старая локальная тестовая сборка с другой подписью, [сначала перенесите раскладки на ПК](https://github.com/mr-lexus/Ovelair/blob/v0.7.0-beta.1/docs/android.md#переход-с-тестового-apk-на-публичный).

## Что попробовать

- Откройте «Баланс топлива», «Прогноз погони» или «Дельта по дистанции». Для сравнения кругов проедьте полный зачётный круг. В справочнике Windows есть поиск и пояснения к показаниям.
- Запустите «Демо AC» или «Демо ACC» на телефоне. Листайте приборы свайпом. В настройках доступны автоматическая частота, 30, 60, 75, 120 FPS и ручной лимит от 1 до 480. Реальная частота зависит от экрана, игры и соединения.
- Включите рамки на любой из 38 панелей и задайте разные цвета для ABS и TC. Если обе системы сработали одновременно, приоритет получает TC.
- В разделе «Приложения» на ПК или «Другие приложения» на телефоне откройте SimGym для тренировки торможения.

[Демо и каталог на русском](https://mr-lexus.github.io/Ovelair/ru/#android) · [Сообщить об ошибке](https://github.com/mr-lexus/Ovelair/issues)

## Installation and updates

**Install this beta manually.** Earlier builds cannot fetch updates. Both apps will check the Beta channel by default. Switch to Stable in Settings if you prefer.

- **Windows x64** · Exit Ovelair from the tray, then run the [installer](https://github.com/mr-lexus/Ovelair/releases/download/v0.7.0-beta.1/Ovelair-Windows-0.7.0-beta.1-x64-setup.exe). The editor requires WebView2. The installer has no Authenticode signature. Check its [SHA-256](https://github.com/mr-lexus/Ovelair/releases/download/v0.7.0-beta.1/SHA256SUMS.txt) before running it. The in-app updater uses the separate `.sig` file.
- **Android 8+** · Install the [APK](https://github.com/mr-lexus/Ovelair/releases/download/v0.7.0-beta.1/Ovelair-Mobile-0.3.0-beta.1.apk) over the public 0.2.0 release and confirm the system prompt. If you have an older local test APK with a different signature, save your layouts to your PC before uninstalling it.

## What to try

- Browse 147 widgets and dashboards on Windows or 144 on Android. Look up fuel strategy, timing and driving inputs in the Windows widget guide.
- Swipe through Demo AC or Demo ACC on Android without a PC. Pick Auto, 30, 60, 75, 120 FPS or a custom limit from 1 to 480. Actual FPS depends on your display, game and connection.
- Set separate ABS and TC border colours on any of the 38 dashboards. TC takes priority during simultaneous interventions.
- Open SimGym in Apps on Windows or More apps on Android for a braking exercise.

[Try the demo and explore the catalog](https://mr-lexus.github.io/Ovelair/#android) · [Report an issue](https://github.com/mr-lexus/Ovelair/issues)

# Ovelair 0.6.0 beta 1 · Ovelair Mobile 0.2.0

Use your phone as a full-screen dashboard for **Assetto Corsa** and **Assetto Corsa Competizione**. The Windows app sends telemetry over Wi-Fi, USB tethering or Bluetooth Classic. Rust draws the instruments on each device. Try either simulator in demo mode without a PC.

- Choose **Instruments** for RPM, speed and gear. **Timing** puts the session summary above standings and lap history. **Conditions** combines weather, track and tyre data. **Strategy** groups refuelling, stint and pit times.
- Stretch widgets to the screen edges, keep proportions or set width and height independently. Preview changes on Android or Windows.
- Use independent layouts or send a linked template to several screens. Assign keys and wheel buttons to a dashboard, display or group. Swipe to change pages on Android.
- Explore 17 new widgets and five configurable dashboards. The catalog has 99 entries on Windows and 96 on Android. Three calibration guides remain on the game monitor.
- Review automatic setup in **Settings → Game setup**. In the original AC, enable Ovelair in **Options → General → UI Modules** and start a new session. Restart ACC if Broadcasting settings change.

**Windows x64** · Exit the old version from the tray, then run `Ovelair_0.6.0_x64-setup.exe`. This installer is unsigned. WebView2 is required. Run one game at a time in a window or borderless mode. There is no native Linux build.

**Android 8+** · Install `Ovelair-Mobile-0.2.0.apk` on ARMv7, ARM64 or x86-64. Enable **Mobile devices** in Windows, scan the QR code on the same local network and verify the codes on both screens. Check both downloads against `SHA256SUMS.txt`.

**Coming from a test APK?** Save your layouts to Windows first. The public APK uses a different signing key, so you must uninstall the test app. Unsynced drafts and local preferences will be lost. Keep your old display on the PC. Select it under **Use display** when you pair again.

[Setup and catalog](https://mr-lexus.github.io/Ovelair/) · [Report an issue](https://github.com/mr-lexus/Ovelair/issues)

## Русский

Телефон или планшет теперь можно использовать как полноэкранную панель для **Assetto Corsa** и **Assetto Corsa Competizione**. ПК передаёт телеметрию по Wi-Fi, через USB-модем или Bluetooth Classic. Приборы рисует Rust на устройстве. Для деморежима ПК не нужен.

- В «Приборах» видны обороты, скорость и передача. В «Хронометраже» над таблицей лидеров и историей кругов расположена сводка сессии. «Условия» показывают погоду, трассу и шины. «Стратегия» объединяет дозаправку, время отрезка и пит-стопа.
- Виджет можно растянуть до краёв экрана, сохранить пропорции или отдельно изменить ширину и высоту. Предпросмотр доступен на телефоне и ПК.
- У каждого экрана могут быть собственные раскладки или связанные шаблоны с индивидуальными настройками. Клавиши и кнопки руля можно назначить на прибор, экран или группу. На телефоне страницы листаются свайпом.
- Добавлены 17 виджетов и пять настраиваемых панелей. В каталоге 99 позиций на Windows и 96 на Android. Три ориентира для калибровки остаются на игровом мониторе.
- Откройте «Настройки → Подключение к играм» и проверьте предложенные изменения. В первой AC включите Ovelair в **Options → General → UI Modules** и начните новый заезд. После изменения настроек Broadcasting перезапустите ACC.

**Windows x64** · Завершите предыдущую версию через значок в трее и запустите `Ovelair_0.6.0_x64-setup.exe`. Установщик без цифровой подписи. Нужен WebView2. Запускайте одну игру в окне или без рамки. Нативной сборки для Linux нет.

**Android 8+** · Установите `Ovelair-Mobile-0.2.0.apk` на ARMv7, ARM64 или x86-64. На ПК включите «Мобильные устройства», отсканируйте QR-код в одной локальной сети и сверьте коды. Контрольные суммы обоих файлов есть в `SHA256SUMS.txt`.

**Переход с тестового APK.** Сначала [сохраните раскладки на ПК](https://github.com/mr-lexus/Ovelair/blob/v0.6.0-beta.1/docs/android.md#переход-с-тестового-apk-на-публичный). Из-за смены подписи тестовое приложение придётся удалить. Несохранённые черновики и настройки телефона пропадут. Оставьте прежний экран на ПК и выберите его в поле «Использовать экран» при повторном сопряжении.

[Настройка и каталог](https://mr-lexus.github.io/Ovelair/ru/) · [Сообщить об ошибке](https://github.com/mr-lexus/Ovelair/issues)
