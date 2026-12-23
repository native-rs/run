<picture>
  <source media="(prefers-color-scheme: dark)" srcset="media/run-dark.svg">
  <img src="media/run-light.svg" alt="Run — запуск приложений и команд" width="100%">
</picture>

# Run

**[Скачать Run для Windows x64](https://github.com/native-rs/run/releases/latest)** · [Интерфейс Run в Design](https://github.com/native-rs/design/blob/main/docs/released-ui.md#run)

[![Run 0.2.4: введённый запрос выделен, команды не найдены](https://raw.githubusercontent.com/native-rs/design/93169535fddf98289bbaafb582229ff329205941/docs/screens/releases/run-0.2.4-search.png)](https://github.com/native-rs/design/blob/93169535fddf98289bbaafb582229ff329205941/docs/screens/releases/run-0.2.4-search.png)

**Кадр 0.2.4.** Фрагмент окна после установки через native Setup: тестовый запрос не находит команд, выбран бирюзовый акцент. [Выпуск](https://github.com/native-rs/run/releases/tag/v0.2.4) · [Проверка установленного окна](https://github.com/native-rs/run/actions/runs/51353490220/job/158654896589) · [Источник кадра и контрольные суммы](https://github.com/native-rs/design/blob/93169535fddf98289bbaafb582229ff329205941/docs/screens/releases/2026-12-23.md). [Кадр 0.2.3](docs/screenshots/run-0.2.3.png) из CI оставлен в архиве, другое семейство установщика.

На странице выпуска выбери `Run-Preview-Setup-<версия>-x64.exe`. Одноимённый файл `.sha256` содержит его контрольную сумму. Слово `Preview` сохранено в имени установщика для совместимости; статус выпуска указан в GitHub Releases.

Открой Run, набери название установленной утилиты или команды. Выбери действие стрелками и нажми Enter. Доступны запуск, настройки Среза, снимок и управление записью истории Clip. Список автоматически учитывает выключенные в Hub связи.

Пока открыт Hub, команды идут через Bridge. Если диспетчер не запущен, Run обращается к локальному каталогу SDK. При обрыве связи после отправки Run не повторяет команду. Run не заменяет системное Win+R и не выполняет произвольные команды оболочки. Его можно открыть самостоятельно или выбрать в Shell для действия «Выполнить». Без Shell Run работает так же.

## Сборка и проверка

[Проверки Windows](https://github.com/native-rs/run/actions/workflows/windows.yml) · Rust и GPUI.

`cargo test --locked` проверяет обработку команд. `cargo build --release --locked` собирает программу локально. Для публикации CI упаковывает `Run.exe` по `setup.json` общим инструментом `native-setup` из SDK. `setup.iss` используется отдельно для тестовой сборки Inno Setup; искать её среди файлов стабильного выпуска не нужно. [Как публикуется проверенный установщик](docs/releases/README.md).
