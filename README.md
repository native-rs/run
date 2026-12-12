<picture>
  <source media="(prefers-color-scheme: dark)" srcset="media/run-dark.svg">
  <img src="media/run-light.svg" alt="Run — запуск приложений и команд" width="100%">
</picture>

# Run

Открой Run, набери название установленной утилиты или команды. Выбери действие стрелками и нажми Enter. Доступны запуск, настройки Среза, снимок и управление записью истории Clip. Список автоматически учитывает выключенные в Hub связи.

Пока открыт Hub, команды идут через Bridge. Если диспетчер не запущен, Run обращается к локальному каталогу SDK. При обрыве связи после отправки Run не повторяет команду. Он не выполняет произвольные команды оболочки.

## Предварительная сборка

[Установщик Windows 11 x64 и проверка](https://github.com/native-rs/run/actions/workflows/windows.yml) · требуется WebView2.

`cargo test --locked` проверяет обработку команд. Для локальной сборки выполни `cargo build --release --locked`, затем собери setup.iss через Inno Setup 6. Ресурсы и параметры тестовой установки описаны в .github/workflows/windows.yml.