<picture>
  <source media="(prefers-color-scheme: dark)" srcset="media/run-dark.svg">
  <img src="media/run-light.svg" alt="Run — запуск приложений и команд" width="100%">
</picture>

# Run

**[Скачать Run для Windows x64](https://github.com/native-rs/run/releases/latest)** · [Интерфейс Run в Design](https://github.com/native-rs/design/blob/main/docs/released-ui.md#run)

[Окно Run 0.2.3](docs/screenshots/run-0.2.3.png) · [Исходный снимок CI](https://github.com/native-rs/run/actions/runs/50471103051/artifacts/17302824549). Пустой список, когда в тестовом профиле нет доступных действий. Кадр взят из Windows-сборки коммита тега 0.2.3; оставлена только область окна. Снимок не подтверждает, что запускали именно опубликованный установщик.

На странице выпуска выбери `Run-Preview-Setup-<версия>-x64.exe`. Одноимённый файл `.sha256` содержит его контрольную сумму. Слово `Preview` сохранено в имени установщика для совместимости; статус выпуска указан в GitHub Releases.

Открой Run, набери название установленной утилиты или команды. Выбери действие стрелками и нажми Enter. Доступны запуск, настройки Среза, снимок и управление записью истории Clip. Список автоматически учитывает выключенные в Hub связи.

Пока открыт Hub, команды идут через Bridge. Если диспетчер не запущен, Run обращается к локальному каталогу SDK. При обрыве связи после отправки Run не повторяет команду. Run не заменяет системное Win+R и не выполняет произвольные команды оболочки. Его можно открыть самостоятельно или выбрать в Shell для действия «Выполнить». Без Shell Run работает так же.

## Сборка и проверка

[Проверки Windows](https://github.com/native-rs/run/actions/workflows/windows.yml) · Rust и GPUI.

`cargo test --locked` проверяет обработку команд. `cargo build --release --locked` собирает программу локально. Для публикации CI упаковывает `Run.exe` по `setup.json` общим инструментом `native-setup` из SDK. `setup.iss` используется отдельно для тестовой сборки Inno Setup; искать её среди файлов стабильного выпуска не нужно. [Как публикуется проверенный установщик](docs/releases/README.md).
