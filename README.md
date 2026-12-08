# Slate

Тюнер Counter-Strike 2 на время одной сессии. Задержка ввода, фреймтайм, чистый фон и полный откат после выхода.

![Windows](https://img.shields.io/badge/platform-Windows%2010%20%2F%2011-1f2328)
![Rust](https://img.shields.io/badge/rust-2021-orange)
![License](https://img.shields.io/badge/license-MIT-blue)
![No telemetry](https://img.shields.io/badge/network-none-lightgrey)

[English version](#english)

---

## Что делает

Slate запускает CS2 через Steam и на время игры приводит Windows в собранное состояние. После закрытия игры возвращает систему ровно к тому виду, который был до запуска.

- 12 системных настроек: питание, планировщик, MMCSS, Game DVR, FSO, GPU preference, Defender.
- Пишет `slate.cfg` рядом с конфигами игры. Твой `autoexec.cfg` не трогается.
- Снимает оверлеи и захват перед стартом: RTSS, Wallpaper Engine, Game Bar, Discord overlay.
- Подменяет интро CS2 на короткую заставку Slate. Файлы Valve возвращаются после сессии.
- Каждое изменение сначала записывается в базу откатов, потом применяется.

Ничего не остаётся навсегда. Даже если закрыть Slate во время игры, скрытый помощник дождётся выхода из CS2 и вернёт систему сам.

## Скриншоты

| Русский | English |
|---|---|
| ![Главная](docs/home-ru.png) | ![Home](docs/home-en.png) |
| ![Настройки](docs/settings-ru.png) | ![Settings](docs/settings-en.png) |

## Настройки сессии

| Что | Значение по умолчанию | Где |
|---|---|---|
| Задержка ввода | `engine_low_latency_sleep_after_client_tick true` | `slate.cfg` |
| Буфер сети | `cl_net_buffer_ticks 0` | `slate.cfg` |
| Фон в игре | `engine_no_focus_sleep 0` | `slate.cfg` |
| Лимит FPS | `fps_max 0` | `slate.cfg` |
| NVIDIA Reflex | `r_low_latency 2` | `slate.cfg` |
| Урон над целью | выключено | настройки |
| График сети и потерь | выключено | настройки |
| FPS и время сервера | выключено | настройки |

## Системные твики

| Твик | Что меняется |
|---|---|
| План питания High performance | ядра не паркуются, USB не спит |
| Game DVR и захват | выключены |
| MMCSS без резерва CPU | `SystemResponsiveness 10` |
| Квант CPU | `Win32PrioritySeparation 26` |
| Задача Games | `Scheduling Category High` |
| Оптимизация полного экрана | снята только в полноэкранном режиме |
| GPU preference | дискретная карта и flip model |
| Ускорение мыши | выключено |
| HAGS | включён, нужна перезагрузка |
| Power throttling | выключен |
| Игровой режим Windows | выключен |
| Папка игры в Defender | исключена на время сессии |

## Как это устроено

1. Снимок текущих значений пишется в `%LOCALAPPDATA%\Slate\backup.db`.
2. Твики применяются и проверяются чтением.
3. Steam запускает CS2 с аргументами `-nojoy -high +fps_max 0 +exec slate`.
4. После выхода из игры каждое значение возвращается из снимка. Ошибки остаются в базе до успешного повтора.
5. При следующем старте Slate проверяет хвосты прошлой сессии и убирает их.

Файлы игры не изменяются, кроме двух интро-роликов. Оригиналы лежат рядом с суффиксом `.slate-orig` и возвращаются на место после сессии.

## Сборка

Нужен Rust stable и Windows 10 или 11.

```powershell
cargo build --release
```

Готовый файл: `target\release\slate.exe`. Манифест требует права администратора, потому что часть твиков пишет в `HKLM`.

Иконки и интро собираются из исходников:

```powershell
python tools\make_intro.py
```

## Требования

- Windows 10 или 11, x64.
- Steam с установленной Counter-Strike 2.
- Права администратора.

## Лицензия

MIT. Подробности в [LICENSE](LICENSE).

Если Slate пригодился, поставь звезду репозиторию. Это помогает проекту в поиске GitHub.

---

## English

# Slate

A session-scoped tuner for Counter-Strike 2. Input latency, frametime, clean background and a full rollback on exit.

### What it does

Slate launches CS2 through Steam and brings Windows into a prepared state for the duration of the game. When the game closes, every recorded value goes back to what it was before launch.

- 12 system tweaks: power plan, scheduler, MMCSS, Game DVR, fullscreen optimization, GPU preference, Defender.
- Writes `slate.cfg` next to the game configs. Your `autoexec.cfg` is never modified.
- Clears overlays and capture tools before launch: RTSS, Wallpaper Engine, Game Bar, Discord overlay.
- Swaps the CS2 intro for a short Slate clip. Valve files return after the session.
- Every change is recorded before it is applied.

Nothing is permanent. If Slate is closed mid-session, a small helper waits for CS2 to exit and restores the system on its own.

### Session config

| What | Default | Where |
|---|---|---|
| Input latency | `engine_low_latency_sleep_after_client_tick true` | `slate.cfg` |
| Net buffer | `cl_net_buffer_ticks 0` | `slate.cfg` |
| Background sleep | `engine_no_focus_sleep 0` | `slate.cfg` |
| FPS limit | `fps_max 0` | `slate.cfg` |
| NVIDIA Reflex | `r_low_latency 2` | `slate.cfg` |
| Damage numbers | off | settings |
| Net and loss graph | off | settings |
| FPS and server time | off | settings |

### System tweaks

| Tweak | Change |
|---|---|
| High performance plan | cores unparked, USB stays awake |
| Game DVR | off |
| MMCSS reservation | `SystemResponsiveness 10` |
| CPU quantum | `Win32PrioritySeparation 26` |
| Games task | `Scheduling Category High` |
| Fullscreen optimization | removed in exclusive fullscreen only |
| GPU preference | discrete adapter and flip model |
| Mouse acceleration | off |
| HAGS | on, reboot required |
| Power throttling | off |
| Windows Game Mode | off |
| Defender game folder | excluded for the session |

### How it works

1. A snapshot of the current values is written to `%LOCALAPPDATA%\Slate\backup.db`.
2. Tweaks are applied and read back for verification.
3. Steam starts CS2 with `-nojoy -high +fps_max 0 +exec slate`.
4. On exit every value is restored from the snapshot. Failures stay in the database and retry later.
5. On the next start Slate checks for leftovers from the previous session and clears them.

Game files are untouched, except the two intro clips. The originals sit next to them with a `.slate-orig` suffix and come back after the session.

### Build

Rust stable, Windows 10 or 11.

```powershell
cargo build --release
```

Output: `target\release\slate.exe`. The manifest asks for administrator rights because some tweaks write to `HKLM`.

### Requirements

- Windows 10 or 11, x64.
- Steam with Counter-Strike 2 installed.
- Administrator rights.

### License

MIT. See [LICENSE](LICENSE).

If Slate is useful, star the repository. It helps the project in GitHub search.
