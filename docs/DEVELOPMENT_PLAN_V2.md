# Poseidon — Новый план разработки v2 (Единое владение)

**Дата:** 2026-12-23  
**Точка отсчёта:** `HEAD = 2abb874` (подробный аудит — `docs/AUDIT_FULL_2026-12-23.md`)  
**Модель работы:** Единый разработчик (полная ответственность за код, тесты, CI и документацию).  
**Незыблемые правила:**
1. «Закрыто» ставит **только зелёный CI на 3 ОС** (Ubuntu, macOS, Windows) + реальные тесты.
2. **Никаких секретов в коде/логах/отчётах** (`ticket`, `X-Hermes-Gateway-Ticket`, `Authorization`, PAT).
3. **Один источник истины** для моста, протокола и документации (никаких параллельных копий и «почти актуальных» статусов).

---

## Фаза 0 — Реанимация CI и закрытие P0-блокеров
**Цель:** Вернуть зелёный CI на 3 ОС и закрыть критические баги безопасности, паник и шторма подпроцессов.  
**Критерий выхода:** CI GREEN на `ubuntu-latest`, `macos-latest`, `windows-latest` + `npm run test:bridge` + `cargo clippy -- -D warnings`.

| Задача | Файл(ы) | Конкретное действие |
|---|---|---|
| **0.1 Починить компиляцию `warn!`** | `src-tauri/src/local_gateway.rs:13` | Добавить `warn` в `use log::{info, debug, warn};`. |
| **0.2 Воспроизводимый CI и `Build Tauri`** | `package-lock.json`, `.github/workflows/ci.yml` | Сгенерировать и закоммитить `package-lock.json`; заменить `npm install` на `npm ci`; диагностировать и исправить причину падения `Build Tauri (debug)` в #80–#82; добавить шаги `npm run test:bridge` и `cargo clippy -- -D warnings`; обновить actions под Node 24. |
| **0.3 Закрыть обход `allow_port` и утечку тикета** | `src-tauri/src/bridge.rs:601-616` | Удалить `bridge.allow_port(port)` из `gateway_ws_open` — разрешать порт **только** из доверенного ответа `ensure` / `mint_local_ws_url`. Редактировать `ticket=` перед записью в `log::info!`. |
| **0.4 Убрать двойной `ensure` и сжигание тикета** | `src-tauri/src/bridge.rs:418-475`, `local_gateway.rs` | Ввести потокобезопасный **TTL-кэш + single-flight** (например, `Mutex` + `Instant`, TTL 5–10с с инвалидацией при ошибке TCP-пробы) для результата `gateway_ensure_reachable()`. В `get_connection` не вызывать `mint_local_ws_url()` повторно и не сжигать одноразовый тикет на этапе чтения статуса (WS-url без тикета или ленивый минт в момент `gateway_ws_open`). |
| **0.5 Заменить ручной HTTP/1.1 клиент** | `src-tauri/Cargo.toml`, `src-tauri/src/bridge.rs:727-840` | Перевести `hermes_api_local` на нормальный HTTP-клиент (`reqwest` с rustls или `ureq` без OpenSSL) либо временно добавить: строгую санитизацию CRLF, `chars().take(...)` вместо байтовых срезов, поддержку `chunked`, `https://`, `ToSocketAddrs`, проброс `request.timeout_ms`, возврат `{ status, ok, data }` и кэшированный `ensure`. |
| **0.6 Убийство зависшего `ensure` по таймауту** | `src-tauri/src/local_gateway.rs:158-174` | Хранить handle дочернего `Child` и гарантированно делать `kill()` + `wait()` при срабатывании таймаута 45с (без утечки detached thread). |
| **0.7 Закрыть path traversal и усилить редакцию логов** | `src-tauri/src/bridge.rs:852-869, 921` | Нормализовать компоненты пути (`..`) и проверять `starts_with(home)` (или `canonicalize`) в `sanitize_workspace_cwd`. Расширить редакцию в `append_ui_log` на `X-Hermes-Gateway-Ticket`, `Authorization`, `Bearer`, `token=`. |
| **0.8 Чистый разбор URL и портов** | `src-tauri/src/local_gateway.rs:94`, `ws_bridge.rs:218` | Удалить дубль `url_parse_ticket` — вынести единую функцию парсинга query-параметров (`ticket` только по точному ключу, не `find("ticket=")`) и корректного разбора `origin` (`http`→80, `https`→443, поддержка IPv6). |

---

## Фаза 1 — Единый TS-мост, зачистка долга и честное закрытие Spike 1
**Цель:** Один типизированный мост вместо 3 расходящихся копий, чистый жизненный цикл шлюза, живой проверенный чат Hermes UI.  
**Критерий выхода:** Артефакт `docs/reports/SPIKE1_RESULT.md` (скриншот живого окна, транскрипт `gateway-ws-frame` раундтрипа, чистый `logs/poseidon-ui.log`, проверка стабильности WebKitGTK на Linux).

1. **Единый источник истины для `window.hermesDesktop` (TS → IIFE):**
   - Собрать единый типизированный модуль `src/desktop-bridge/` через `esbuild` в `dist/poseidon-bootstrap.iife.js` (с `include_str!` из `lib.rs` и `rerun-if-changed` в `build.rs`).
   - Проверить CI-шагом, что сгенерированный бандл актуален и покрыт `tsc --noEmit` + `npm run test:bridge`.
   - **Удалить** 7 мёртвых TS-файлов-дублей и устаревший ручной `<script>` в `src/renderer-placeholder/index.html` (перевести placeholder на общий бандл или оставить минимальную диагностическую страницу).
   - Убрать дублирующиеся ключи в `poseidon-bootstrap.js` (`339-345` / `351-357`), объединить `getConnection` и `getConnectionFor`, прекратить вызов `get_connection` из `getBootProgress`.
2. **Консолидация жизненного цикла Gateway:**
   - Заморозить / вынести в `legacy/` или удалить `src-tauri/src/gateway.rs` (477 строк, старый `hermes serve:8642`), зафиксировать один канонический путь в `ADR-009` / `ADR-017`: `hermes gateway ensure --json` + `gateway.sock` (`session-ticket`).
   - Уточнить поведение без `systemd` (fallback/прямой запуск), чтобы dev и prod работали предсказуемо.
   - Убрать двойной `#[allow(dead_code)]` в `connection_state.rs:105-106`.
3. **Сверка контрактов с апстримом:**
   - Зафиксировать актуальный commit SHA Hermes Agent в `docs/UPSTREAM.md`.
   - Выровнять формы `HermesConnection`, `BootProgress`, `ProfileInfo`, `worktrees`, `settings` и структуру ошибок `api()` строго по апстрим-типам.
4. **Надёжный dev-скрипт:**
   - В `scripts/dev-hermes-ui.sh` падать с ненулевым кодом, если Vite `:5174` не поднялся за 60с; гарантированно завершать всю process group Vite при выходе (без сирот).
5. **Навести порядок в `docs/`:**
   - Пометить устаревшие статусы (`EPOCH_3_STATUS.md`, `EPOCH_3_PLAN.md`, `MIGRATION_PLAN.md`, противоречивый `SPIKE1_STATUS.md`) ссылкой на актуальные `AUDIT_FULL_2026-12-23.md` и `DEVELOPMENT_PLAN_V2.md`.
6. **Верификация и закрытие Spike 1:**
   - Прогнать живой сценарий: запуск → подключение → выбор профиля → отправка сообщения → потоковый ответ → переподключение.
   - Зафиксировать доказательства в `docs/reports/SPIKE1_RESULT.md`.

---

## Фаза 2 — Продакшен-упаковка и харденинг безопасности
**Цель:** Перевести Poseidon с dev Vite на настоящий собранный `apps/desktop` `dist` и закрыть все релизные блокеры безопасности.  
**Критерий выхода:** Release-сборка запускает встроенный `dist` без Vite, строгий CSP, пройден чек-лист безопасности, сняты метрики в `docs/METRICS.md`.

1. **Встроенный `dist` вместо dev-сервера:**
   - Настроить воспроизводимую сборку/вендоринг `apps/desktop` `dist` в `frontendDist` Tauri; оставить `configs/tauri.hermes-dev.json` строго для локальной разработки.
2. **Строгий CSP и минимальные привилегии:**
   - Убрать `'unsafe-inline'` из `src-tauri/tauri.conf.json` и полностью отвязать прод от `"csp": null`.
   - Перевести на `"withGlobalTauri": false`, оформить Tauri App Manifest / scoped ACL в `src-tauri/build.rs` для кастомных команд (`gateway_*`, `hermes_api`, `open_*`, `append_ui_log`).
   - Удалить неиспользуемые `shell:allow-open` и `core:event:allow-emit` из `src-tauri/capabilities/default.json`.
3. **Криптостойкий nonce:**
   - Заменить `uuid_v4_simple()` (`local_gateway.rs:362`, `SystemTime::now().as_nanos()`) на крейт `uuid` (v4) / `getrandom`.
4. **Замер метрик (`ADR-011`):**
   - Зафиксировать в `docs/METRICS.md` честное сравнение с Electron-эталоном: холодный старт (ms), RSS в простое и под диалогом (MiB), размер установщика (Linux `.deb`/`.AppImage`, macOS `.dmg`, Windows `.msi`).

---

## Фаза 3 — Паритет функций, Windows/macOS и автотесты
**Цель:** Довести оболочку до повседневного использования на всех трёх ОС.  
**Критерий выхода:** Покрыты критические API `hermesDesktop`, Windows работает со шлюзом без `#[cfg(unix)]`-заглушек, автотесты паритета зелёные в CI.

1. **Паритет `window.hermesDesktop` по приоритетам:**
   - Диалоги с поддержкой `filters` и корректным `defaultPath` в save-диалоге.
   - Буфер обмена (текст + вставка скриншотов в чат через `tauri-plugin-clipboard-manager`).
   - Глобальные шорткаты (`tauri-plugin-global-shortcut`) и системный трей.
   - Безопасное хранение ключей/токенов (`keyring-rs` / stronghold).
   - Нативные уведомления и автообновление с `ed25519`-подписью (`tauri-plugin-updater`).
2. **Кроссплатформенный Gateway-транспорт (Windows):**
   - Реализовать Windows-discovery шлюза и транспорт до control endpoint (named pipe / loopback TCP вместо Unix socket `gateway.sock`), убрать `#[cfg(unix)]`-ограничение с `ws_bridge` и `hermes_api`.
3. **Тестовый харнес:**
   - Записанные эталонные (golden) WS/REST-транскрипты для прогона в CI без запущенного Python-шлюза.
   - Расширенный набор unit-тестов на `bridge.rs` (санитизация CRLF, `sanitize_workspace_cwd`, редакция логов, TTL-кэш `ensure`, `origin_host_port`) и `ws_bridge.rs` (отказ на неразрешённый порт при реальном вызове `gateway_ws_open`).
   - Смоук-проверки UI (Playwright / WebDriver по собранному `dist`).

---

## Фаза 4 — Долгосрочная стратегия Strangler Fig (Rust Core)
**Цель:** Постепенно уменьшать зависимость от Python/Electron-прослоек за счёт стабильного контракта.

1. **Спецификация и вклад в апстрим (Nous Research):**
   - Версионированный контракт `hermesDesktop` + явный injectable WS-транспорт (чтобы убрать глобальный monkey-patch `window.WebSocket`) + стабильная спецификация `ensure` / control socket.
2. **Поэтапный перенос в Rust:**
   - Discovery и клиент Gateway-протокола (единый типизированный модуль вместо обёрток над CLI).
   - Read-only просмотрщик истории сессий (SQLite / FTS5 на Rust — мгновенный поиск).
   - Выборочный перенос горячих локальных операций по результатам профилирования.

---

## Немедленный следующий шаг

Как только подтвердишь старт реализации и (при необходимости) дашь свежий токен для push в GitHub — начинаем **Фазу 0** с коммита на стабилизацию CI (#80–#82) и закрытие всех 9 пунктов P0 (`local_gateway.rs`, `bridge.rs`, `ws_bridge.rs`, `package-lock.json`, `ci.yml`).
