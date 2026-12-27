# Установщики Ekkya Studio

В каждом пакете находятся три программы одной версии, медиабиблиотеки, плагины, сканер, две локальные видеоинструкции и уведомления о зависимостях. Данные оператора хранятся отдельно. Не включайте личные библиотеки, служебные копии, исходные материалы для сравнения или портативный каталог пользователя в дерево для сборки установщика.

## Прежде чем начать

- Работайте из корневого каталога проекта. Нужны [зависимости разработчика](README.md), Rust, Python 3.11 или новее и подходящий GStreamer SDK.
- Для каждой сборки указывайте новые каталоги вывода. Сборщики отклоняют существующие файлы результатов. Версия берётся из `workspace.package.version` в `Cargo.toml`.
- Примеры команд используют синтаксис Bash. Для PowerShell задайте свои пути и используйте однострочные команды Python.
- Прогоните `cargo test --locked --workspace --exclude ekkya-migrator --all-targets` и `cargo test --locked -p ekkya-migrator --all-targets` отдельно. На macOS при совместной сборке Cargo объединяет настройки графических библиотек Studio (wgpu) и Migrator (glow), из-за чего меняется сигнатура `eframe::App::on_exit`.
- На Linux запустите `python3 -m unittest discover -s packaging -p 'test*.py'` и `python3 -m unittest discover -s packaging/linux -p 'test*.py'`.

Перед сборкой определите номер версии для имени установщика.

```sh
version=$(python3 -c 'import tomllib; print(tomllib.load(open("Cargo.toml", "rb"))["workspace"]["package"]["version"])')
```

## Linux x86_64

Для каждой системы необходимо проверить совместимость glibc и графических драйверов. Сборка для Arch Linux не гарантирует запуск с более старыми библиотеками. Путь к сканеру и каталогу плагинов можно уточнить по локальной установке GStreamer.

```sh
cargo build --release --locked --bins
python3 packaging/collect_notices.py --target x86_64-unknown-linux-gnu --output artifacts/notices-linux
python3 packaging/linux/collect_runtime.py \
  --worker target/release/presenter-media-worker \
  --plugin-dir /usr/lib/gstreamer-1.0 --plugin-dir .local/runtime/gstreamer-1.0 \
  --output artifacts/runtime-linux
python3 packaging/bundle.py --platform linux --bin-dir target/release \
  --notices artifacts/notices-linux --runtime-dir artifacts/runtime-linux \
  --output artifacts/app-linux
cp packaging/linux/wizard.py artifacts/app-linux/wizard.py
python3 packaging/linux/build.py --source artifacts/app-linux \
  --output artifacts/Ekkya-Studio-${version}-Linux-x86_64.run
artifacts/Ekkya-Studio-${version}-Linux-x86_64.run --check
```

Сборщик проверяет ELF, файлы запуска и медиадвижок. Для дополнительного проверенного набора используйте второй аргумент `--plugin-dir`. Графический мастер запускается через GTK 3 и PyGObject, резервный диалог через KDialog. В консоли поддерживается `--install`. [Установка на ноутбук и запуск](../docs/LINUX-APPLICATION.md).

## Windows x64

Для локальной сборки использован 64-разрядный MinGW. В `WIN_GST` укажите корень соответствующего GStreamer runtime с каталогами `bin`, `lib` и `libexec`. В `WIN_LICENSES` укажите каталог лицензий из пакета разработки той же версии. Нужны `llvm-readobj`, NSIS 3 с Unicode и при использовании `--strip-windows` утилита `llvm-strip` либо `x86_64-w64-mingw32-strip`. При кросс-компиляции заранее настройте целевой компоновщик и пути pkg-config к SDK.

```sh
cargo build --target x86_64-pc-windows-gnu --locked --release --bins
python3 packaging/collect_notices.py --target x86_64-pc-windows-gnu --output artifacts/notices-win
python3 packaging/native_runtime.py --platform windows \
  --bin-dir target/x86_64-pc-windows-gnu/release --prefix "$WIN_GST" \
  --notices artifacts/notices-win --licenses "$WIN_LICENSES" --strip-windows \
  --output artifacts/app-win
python3 packaging/windows/build.py --source artifacts/app-win \
  --output artifacts/Ekkya-Studio-${version}-Windows-x64.exe
```

Мастер показывает выбранную папку, установленную версию и расчёт свободного места. При обновлении выбирает путь из регистрации установленной программы. Путь можно изменить. В тихом режиме последним параметром передайте `/D=C:\Apps\Ekkya Studio`. Установка выполняется для текущего пользователя. Дождитесь окончания мероприятия. Если идёт запись, завершите её и убедитесь, что файл сохранён. Затем выберите «Статус» → «…» → «Остановить показ» и закройте редактор. Если процесс показа не запустился, достаточно закрыть редактор. Обычное закрытие окна редактора сохраняет работающий показ в фоне.

Запустите мастер под тем же пользователем. Удалять старую версию вручную не требуется. Мастер обновляет свою установку в `%LOCALAPPDATA%\Programs\Ekkya Studio`, принимает пустую папку и распознаёт оставшийся после сбоя 0.2.9 нулевой файл `.ekkya-install`, если рядом больше ничего нет. Если в основной папке находятся посторонние файлы без корректной отметки установки, мастер предложит соседнюю папку `Ekkya Studio (x64)`. Этот выбор сохраняется при обновлениях. Деинсталлятор удаляет файлы по списку и сохраняет библиотеку.

В режиме `/S` мастер не выбирает соседнюю папку за пользователя. Код 5 означает конфликт содержимого папки. Код 32 означает, что приложение ещё работает или папка недоступна для записи. Код 0 означает успех. Для проверки графического мастера в отдельном сеансе Xvfb с Wine предназначен `scripts/verify_windows_installer.py`.

Перед завершением мастер готовит локальный кэш плагинов видео и аудио. В это время видна строка «Подготовка видео и аудио…». Особенно на первом запуске этап может занять несколько десятков секунд. Команда `presenter-runtime.exe --prepare-media` завершается без создания рабочего пространства, окна и слушателя показа. Если кэш отсутствует, при следующем запуске показ подготовит его в фоне. По умолчанию используется `%LOCALAPPDATA%\Ekkya Studio\Cache\gstreamer-x64.bin`.

После запуска проверьте «Статус» → «…». При ошибке соединения используйте команду «Открыть журнал показа», если файл уже создан. По умолчанию журнал находится в `%APPDATA%\PresentationStudio\Presenter\data\runtime.log`. Имя каталога данных сохранено для совместимости с предыдущими версиями.

В графическом тестовом сеансе Windows с Python 3.11+ можно проверить первый запуск, повторное подключение и защиту от чужого рабочего пространства. Укажите фактический путь к программе. Тест использует отдельный порт и временную библиотеку.

```powershell
python scripts/verify_windows_startup.py --operator "$env:LOCALAPPDATA\Programs\Ekkya Studio\presenter.exe"
```

## macOS Universal 2

В DMG находится собственный мастер на AppKit. Он проверяет идентификатор приложения и версию, позволяет выбрать каталог и показывает оценку свободного места до и после замены. Для подготовки копии должно хватать места на новое приложение целиком. После копирования мастер сверяет версию и размер, затем заменяет приложение через API файлового менеджера. Доступны локализации на русском и английском.

Для сборки нужны macOS SDK, обе цели Rust, GStreamer Universal, clang, lipo и otool. На Mac используются codesign и hdiutil. Для кросс-сборки нужны LLVM, rcodesign, mkfs.hfsplus, fsck.hfsplus и утилиты dmg и hfsplus из [сборки Mozilla](https://github.com/mozilla/libdmg-hfsplus). Укажите компиляторы в `CC_x86_64_apple_darwin` и `CC_aarch64_apple_darwin`. Для уведомлений включите зависимости обеих архитектур.

```sh
cargo build --locked --release --bins --target aarch64-apple-darwin --target x86_64-apple-darwin
mkdir -p artifacts/universal
for program in presenter presenter-runtime presenter-media-worker
do
  lipo -create "target/aarch64-apple-darwin/release/$program" "target/x86_64-apple-darwin/release/$program" -output "artifacts/universal/$program"
  chmod +x "artifacts/universal/$program"
done
python3 packaging/collect_notices.py --target x86_64-apple-darwin --target aarch64-apple-darwin --output artifacts/notices-mac
python3 packaging/native_runtime.py --platform macos --bin-dir artifacts/universal --prefix "$MAC_GST" --licenses "$MAC_LICENSES" --notices artifacts/notices-mac --output artifacts/app-mac
python3 packaging/macos/dmg.py --source artifacts/app-mac --output artifacts/Ekkya-Studio-${version}-macOS-Universal.dmg
```

Прежний генератор PKG оставлен для воспроизведения старых сборок. На сайте публикуется DMG.

## Ekkya Migrator

Для каждого варианта запустите соответствующие команды после сбора лицензий Studio для тех же архитектур. Мастер Windows выпускается в виде EXE и ZIP с инструкцией, мастер macOS — в виде ZIP с универсальным приложением и инструкцией. Сборщик проверяет архивы и сохраняет контрольные суммы в каждом каталоге.

```sh
cargo build --locked --release -p ekkya-migrator --target x86_64-pc-windows-gnu
python3 packaging/migrator.py --windows target/x86_64-pc-windows-gnu/release/ekkya-migrator.exe \
  --output artifacts/migrator-win

cargo build --locked --release -p ekkya-migrator --target aarch64-apple-darwin --target x86_64-apple-darwin
python3 packaging/migrator.py --mac-target target --output artifacts/migrator-mac
```

## Публикация

[Порядок подготовки подписанных манифестов](../docs/STUDIO-RELEASES.md) описывает сборку сайта, контроль установщиков на всех платформах и проверку загрузок после переключения версии.

## Ограничения предварительной сборки

У Windows нет подписи издателя. У приложения для macOS локальная подпись, отсутствуют Developer ID и нотариализация. ОС может заблокировать установку. Для стабильного выпуска нужны проверка на физических системах, подписи издателя и проверка условий распространения зависимостей и кодеков.

