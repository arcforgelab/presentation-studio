# Ekkya Migrator

[Инструкция для оператора](../../docs/MIGRATOR.md)

Отдельная программа для Windows x64 и macOS Universal 2. Использует библиотеки разбора ProPresenter, модель Ekkya и SQLite из Studio. Работает без сетевого сервиса, стороннего медиадвижка, установленного ProPresenter и установки шрифтов в ОС. Основную Studio не запускает до команды пользователя.

## Сборка

Нужны Rust из рабочего пространства, компилятор C для встроенной SQLite, компилятор ресурсов Windows и macOS SDK. Для MinGW укажите WINDRES, если программа называется иначе. На Mac установите обе цели Rust. Сборка не требует GStreamer.

```sh
cargo build --locked --release -p ekkya-migrator --target x86_64-pc-windows-gnu
cargo build --locked --release -p ekkya-migrator --target x86_64-apple-darwin --target aarch64-apple-darwin
python3 packaging/migrator.py \
  --windows target/x86_64-pc-windows-gnu/release/ekkya-migrator.exe \
  --mac-target target --output artifacts/migrator
```

Сценарий сборки использует Python 3.11+, lipo или llvm-lipo, codesign на Mac либо rcodesign при кросс-сборке. Укажите новый выходной каталог. Файлы пользователя в дистрибутивы не включаются. Инвентаризация зависимостей выполняется через автономный cargo metadata и cargo tree. Нужны локальные исходники зависимостей для всех трёх целей. Сценарий не подписывает файл Windows сертификатом издателя и не выполняет нотариальное заверение приложения.

## Проверки

```sh
cargo test --locked -p ekkya-migrator
cargo test --locked -p presenter-store -p presenter-compat -p presenter-profile
cargo clippy --locked -p ekkya-migrator --all-targets --no-deps -- -D warnings
```

Если доступна закрытая локальная копия в reference/windows/workspace/ProPresenter, запустите также `cargo test --locked -p ekkya-migrator -- --include-ignored`. Тесты используют временные папки. Конвертер можно проверять на машине сборки без графического сеанса. Для других платформ мастер отключён.

## Автоматизация

На Windows используйте `Start-Process -Wait -PassThru` или `start /wait` и проверяйте код завершения. Для журналов графического exe перенаправьте stdout и stderr. На Mac исполняемый файл расположен внутри Ekkya Migrator.app/Contents/MacOS.

```text
ekkya-migrator --source PATH --output NEW_FOLDER [--check] [--bundle] [--media DIR] [--fonts DIR] [--system-fonts]
ekkya-migrator --source FILE.presenter --output NEW_FOLDER [--check]
```

Родитель NEW_FOLDER должен существовать. Существующая папка назначения остаётся без изменений. При --check база создаётся во временной папке на выбранном томе и удаляется после проверки. --bundle добавляет Ekkya.presenter. --system-fonts разрешает локальный поиск в стандартных системных и пользовательских папках шрифтов. --fonts указывает ещё одну папку для поиска используемых гарнитур, --media переносит все распознанные медиа выбранной папки.

## Формат

- Studio/library.sqlite3 и Studio/workspace.json содержат основной профиль с локальными путями. В SQLite дополнительно сохраняются оригиналы. Имена для извлечённых медиа и шрифтов генерируются программой.
- Studio/operator-layout.json содержит шаблоны плейлистов, группы очистки и совместимые предустановки записи без адресов и ключей.
- Studio/show-state/show-state.json содержит остановленные таймеры и начальное состояние показа при наличии Timers.
- Исходники конфигурации и плейлистов хранятся в native_sources. При переносе между компьютерами мастер восстанавливает локальные файлы оператора из данных .presenter. Переносить готовую папку Studio вручную нельзя из-за абсолютных путей.
- Перед публикацией мастер проверяет все рабочие медиассылки, отключает назначения физических выходов, повторно открывает SQLite и проверяет наличие обязательных оригиналов. Результат публикуется переименованием подготовленной соседней папки. В случае ошибки открытые ранее профили Studio не затрагиваются.
