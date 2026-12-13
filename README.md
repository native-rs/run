<picture>
  <source media="(prefers-color-scheme: dark)" srcset="media/run-dark.svg">
  <img src="media/run-light.svg" alt="Run — запуск приложений и команд" width="100%">
</picture>

# Run

**[Скачать Run 0.2.1 Preview для Windows 11 x64](https://github.com/native-rs/run/releases/download/v0.2.1/Run-Preview-Setup-0.2.1-x64.exe)** · [SHA-256](https://github.com/native-rs/run/releases/download/v0.2.1/Run-Preview-Setup-0.2.1-x64.exe.sha256) · [Все выпуски](https://github.com/native-rs/run/releases)

Открой Run, набери название установленной утилиты или команды. Выбери действие стрелками и нажми Enter. Доступны запуск, настройки Среза, снимок и управление записью истории Clip. Список автоматически учитывает выключенные в Hub связи.

Пока открыт Hub, команды идут через Bridge. Если диспетчер не запущен, Run обращается к локальному каталогу SDK. При обрыве связи после отправки Run не повторяет команду. Он не выполняет произвольные команды оболочки.

## Предварительная сборка

[Проверки Windows](https://github.com/native-rs/run/actions/workflows/windows.yml) · Rust и GPUI.

`cargo test --locked` проверяет обработку команд. Для локальной сборки выполни `cargo build --release --locked`, затем собери setup.iss через Inno Setup 6. Ресурсы и параметры тестовой установки описаны в .github/workflows/windows.yml.