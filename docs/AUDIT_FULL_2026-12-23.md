# Poseidon — Глубокий технический аудит кодовой базы (`HEAD = 2abb874`)

**Дата:** 2026-12-23  
**Репозиторий:** `https://github.com/radioheroinfm/Poseidon.git` (клонирован локально в `/app/applet/poseidon`)  
**Проверенный срез:** `2abb87491d85ddf0007c3727910f1470ff54ea7e` (дельта от `f16f8d7`: ~40 коммитов за 2026-11-18 .. 2026-12-11)  
**Роль:** Передача полной разработки в единое владение (новый ведущий разработчик).

---

## 0. Методология и честные ограничения среды

В соответствии с Законами №2 (Честность) и №11 (Зелёный CI на 3 ОС):
- ✅ **Выполнен построчный разбор** всего рабочего кода (`4 928` LOC: `src-tauri/src/*.rs`, `src/desktop-bridge/*`, `src/renderer-placeholder/index.html`, `scripts/*`), `Cargo.toml`, `Cargo.lock`, `tauri.conf.json`, `capabilities/default.json`, `configs/tauri.hermes-dev.json`, `.github/workflows/ci.yml` и проектной документации `docs/`.
- ✅ **Локально прогнаны JS-тесты моста:** `node --test poseidon/scripts/test-bootstrap.mjs` → **11/11 PASS** (Node `v22.24.0`).
- ⚠️ **`rustc` / `cargo` отсутствуют в текущем контейнере**, поэтому Rust-код проверялся статически, без локальной компиляции и `cargo test`.
- ⚠️ **Логи GitHub Actions недоступны (HTTP 403 по токену)**: проверены метаданные `/actions/runs`, `/jobs` и `/check-runs/*/annotations` (точные упавшие шаги и коды выхода зафиксированы ниже).

---

## 1. Сводка объёма кода и текущего статуса CI

### 1.1. Объём исходного кода (`HEAD = 2abb874`)

| Слой | Файлы | Строк (LOC) | Статус в рантайме |
|---|---|---:|---|
| Rust Core (`src-tauri/src/`) | `bridge.rs` (936), `ws_bridge.rs` (736), `local_gateway.rs` (520), `gateway.rs` (477), `connection_state.rs` (148), `lib.rs` (122), `main.rs` (6) | **2 945** | `gateway.rs` устарел (`serve:8642`); боевой путь — `local_gateway.rs` + `ws_bridge.rs` + `bridge.rs` (`#[cfg(unix)]`) |
| Live JS Bridge | `src/desktop-bridge/poseidon-bootstrap.js` | **652** | Единственный реально исполняемый мост в WebView (`include_str!` + `initialization_script`) |
| Dead/Legacy TS Bridge | `index.ts` (184), `poseidon-gateway-socket.ts` (117), `types.ts` (91), `hermes-desktop-types.ts` (90), `hermes-desktop-proxy.ts` (87), `install-hermes-desktop.ts` (75), `open-gateway-socket.ts` (20) | **664** | **Не подключены к WebView.** `tsc --noEmit` проверяет только этот мёртвый код! |
| Placeholder UI | `src/renderer-placeholder/index.html` | **277** | Содержит **третью** ручную копию `window.hermesDesktop` (со старым типом `getGatewayWsUrl`) |
| Scripts & Tests | `test-bootstrap.mjs` (236), `dev-hermes-ui.sh` (63), `kolyan-verify.sh` (53), `kolyan-verify.ps1` (38) | **390** | `test-bootstrap.mjs` не запускается в CI |
| **Итого** | **20 файлов** | **4 928** | |

### 1.2. Статус GitHub Actions CI

| CI Run | Commit | Дата | Ubuntu | macOS | Windows | Факт падения |
|---|---|---|---|---|---|---|
| `#75`–`#78` | `e5a8bd8..7e7c914` | 2026-11-22 | 🟢 | 🟢 | 🟢 | Зелёные |
| `#79` | `8090d72` | 2026-11-22 | 🟢 | 🟢 | 🟢 | **Последний зелёный CI** |
| **`#80`** | `e776829` | 2026-12-11 | 🔴 | 🔴 | 🔴 | `Build Tauri (debug)` exit code `1` |
| **`#81`** | `2c85a5a` | 2026-12-11 | 🔴 | 🔴 | 🔴 | `Build Tauri (debug)` exit code `1` |
| **`#82`** | `2abb874` | 2026-12-11 | 🔴 | ⚪ cancelled | 🔴 | Ubuntu: `Cargo test` exit `101`; Windows: `Build Tauri (debug)` exit `1` |

---

## 2. Что реально сделано хорошо (активы проекта)

1. **Вариант D (`ADR-016`) реализован и проверен модульными тестами JS:**
   - `lib.rs` инжектирует `BOOTSTRAP_JS` через `initialization_script` при `POSEIDON_HERMES_UI=1`.
   - `PoseidonWebSocket` (`poseidon-bootstrap.js`) — синхронный конструктор с буферизацией `_queue` до `onopen`, сериализованной отправкой `_chain`, промоцией `?ticket=` в subprotocol и прозрачным фоллбэком на нативный `WebSocket` для HMR.
   - `node --test scripts/test-bootstrap.mjs` → **11/11 PASS**.
2. **Многосессионный `WsBridge` (`src-tauri/src/ws_bridge.rs`):**
   - Опрос чтения с коротким таймаутом (`25ms`), `generation`-гард против гонок закрытия, таймаут TCP-коннекта (`3s`) и рукопожатия (`5s`).
   - 4 интеграционных loopback-теста: `outbound_is_not_delayed_by_the_read_timeout`, `sessions_are_independent`, `open_refuses_unannounced_port_without_dialing`, `server_side_close_is_reported_with_code`.
3. **Зафиксирован `Cargo.lock`** (`tauri = 2.12.7`, `tungstenite = 0.24.0`).
4. **`build.rs`** содержит `cargo:rerun-if-changed=../src/desktop-bridge/poseidon-bootstrap.js`.
5. **Базовая ротация логов UI** (`append_ui_log` в `bridge.rs:905-910`, мягкий лимит ~2 MiB).
6. **Таймаут 45с на `hermes gateway ensure --json`** (`local_gateway.rs:165`).
7. **Реализован базовый REST-прокси `hermes_api`** (`bridge.rs:727-840`) через `purpose = "native-http"` и заголовок `X-Hermes-Gateway-Ticket`.

---

## 3. Критические баги и регрессии (🔴 P0)

### P0-1. Гарантированная ошибка компиляции в CI #82 (`local_gateway.rs:13, 133`)
- В строке `13` импортированы только `use log::{info, debug};`.
- В строке `133` внутри `gateway_ensure_reachable()` (`#[cfg(unix)]`) вызывается макрос `warn!(...)`.
- **Результат:** `rustc` гарантированно падает (`exit code 101`) на Ubuntu/macOS при сборке `Cargo test`.

### P0-2. Регрессия `Build Tauri (debug)` на всех 3 ОС в CI #80–#82
- Последний зелёный прогон — `#79` (`8090d72`, 2026-11-22). С `#80` (`e776829`, 2026-12-11) шаг `Build Tauri (debug)` падает с кодом `1` на Ubuntu, macOS и Windows, хотя `Cargo.toml` и `package.json` в `e776829` не менялись.
- **Корневые причины риска в CI (`.github/workflows/ci.yml`):**
  - В репозитории **нет `package-lock.json`**, а CI гоняет `npm install` (строка `36`) — плавающий `@tauri-apps/cli: ^2.0.0` мог обновиться между 22 ноября и 11 декабря и разойтись с `tauri` / Node 20.
  - Нет прогона `npm run test:bridge` и `cargo clippy -- -D warnings`.
  - `actions/checkout@v4` и `actions/setup-node@v4` на `node-version: 20` требуют актуализации под Node 24.
- **Точную строку ошибки `Build Tauri (debug)`** нужно снять при первом запуске с доступом к логам Actions или локально с `cargo`.

### P0-3. Полный обход защиты `allowed_port` + утечка тикета в лог (`bridge.rs:612-615`)
```rust
if let Some(port) = crate::ws_bridge::ws_url_port(&url) {
    bridge.allow_port(port); // <-- порт берётся из URL, присланного WebView!
}
log::info!("gateway_ws_open id={} url={}", id, url); // <-- пишет ?ticket=... в открытый лог!
```
- `allow_port` должен выставляться **исключительно** из доверенного ответа `ensure --json` / `mint_local_ws_url()`, а не из URL рендерера. Сейчас любой XSS в WebView может пробить любой локальный порт `ws://127.0.0.1:<ANY>/api/ws`.
- Логирование сырого `url` раскрывает одноразовый `ticket=` в системный лог.

### P0-4. Тройной/четверной `ensure --json` + сожжённый тикет в `get_connection` (`bridge.rs:418-475`)
- Строка `418` вызывает `gateway_ensure_reachable()` (до 3× subprocess `hermes gateway ensure --json`, каждый с таймаутом до 45с).
- Строка `433` прямо пишет в комментарии: `// ensure --json already ran once above (mint_local_ws_url would ensure again)`.
- Строка `451` **всё равно** вызывает `mint_local_ws_url()`, который повторно запускает `gateway_ensure_reachable()` (ещё 1–3 спавна Python!) **и** минтит 30-секундный одноразовый тикет прямо в `connection.wsUrl`.
- Строка `473` повторно обновляет `allow_port` из `origin.rsplit(':').next()`, что ломается при наличии пути/слэша или IPv6.
- **Нет single-flight и TTL-кэша** на `ensure` — каждый вызов `get_connection` и каждый REST-запрос `hermes_api` порождает новый Python-процесс.

### P0-5. Ручной HTTP/1.1 клиент в `hermes_api_local` (`bridge.rs:727-840`)
Накоплено сразу **7 дефектов**:
1. **Паники на UTF-8 срезах** (`819`, `824`, `837`): `&body[..body.len().min(200)]` / `120` / `300` — роняют поток на кириллице и эмодзи.
2. **Нет декодирования `Transfer-Encoding: chunked`** — любой chunked-ответ ломает `serde_json::from_str`.
3. **CRLF-инъекция** (`771-778`): `request.path` и `request.profile` подставляются в HTTP-заголовки без санитизации `\r` / `\n`.
4. **Нет поддержки `https://` и DNS-имён**: `760-764` ставит порт `80` по умолчанию даже для `https://`, а `790-792` делает `parse::<SocketAddr>()` (падает на `localhost` и IPv6 без скобок).
5. **Игнорируется `request.timeout_ms`**: `read_timeout` захардкожен на `15s` (`796`).
6. **Спавн `ensure` на каждый HTTP-запрос** (`732`): UI-запросы к REST API тормозят в разы.
7. **Теряется HTTP-статус и заголовки**: клиент возвращает голое тело вместо структурированного `{ status, ok, body }` (404/422/500 обрабатываются криво).

### P0-6. Утечка зависших дочерних процессов в `gateway_ensure_json` (`local_gateway.rs:158-174`)
- При срабатывании `rx.recv_timeout(Duration::from_secs(45))` отсоединённый поток (`std::thread`) оставляет дочерний процесс `hermes gateway ensure --json` жить вечно — нет `kill()` / отмены при таймауте.

### P0-7. Path traversal в `sanitize_workspace_cwd` (`bridge.rs:852-869`)
- Относительные пути вида `../../etc/passwd` просто конкатенируются с `home` (`format!("{}/{}", home, t)`) без нормализации и проверки `starts_with(home)`.

### P0-8. Неполная редакция секретов в `append_ui_log` (`bridge.rs:921`)
- Фильтр ловит только `"ticket="` и `"hermes-gateway-ticket."`, но пропускает `X-Hermes-Gateway-Ticket` и `Authorization: Bearer ...`.

### P0-9. Парсер `origin_host_port` (`local_gateway.rs:94-125`) и `parse_ticket_url` (`ws_bridge.rs:218`)
- `origin_host_port` не различает `http://` (80) и `https://` (443) и ломается на IPv6-литералах.
- `parse_ticket_url` ищет подстроку `"ticket="` (риск ложного совпадения с `myticket=`) вместо разбора query-параметров через `url` / точный сплит по `&`.

---

## 4. Архитектурный и инженерный техдолг (🟠 P1)

1. **Размноженный и разъехавшийся мост (3 реализации):**
   - В окне реально работает только `poseidon-bootstrap.js` (652 строки ручного JS без проверки типов).
   - 7 TS-файлов в `src/desktop-bridge/` (664 строки) — мёртвый код, который только создаёт ложное ощущение безопасности от зелёного `tsc --noEmit`.
   - `src/renderer-placeholder/index.html` содержит третью копию `window.hermesDesktop` с устаревшей сигнатурой `getGatewayWsUrl`.
2. **Дубли внутри `poseidon-bootstrap.js`:**
   - Строки `339-345` (`claimStartupLatency`, `getDefaultProjectDir`, `sanitizeWorkspaceCwd`) скопированы один-в-один на строках `351-357` с разъехавшимися отступами.
   - `getConnection` и `getConnectionFor` (`281`) дублируют логику и расходятся по обработке `base_url` / `api_origin`.
   - `getBootProgress` (`299`) дёргает `get_connection` при `!b.ready`, провоцируя волну спавнов `ensure --json` на поллинге прогресса!
   - `api()` оборачивает/нормализует только ошибки/ответы `/worktree/i`.
   - `errCount`/`consoleCount` молча перестают писать логи после лимита.
3. **Дубли и мусор в Rust:**
   - `url_parse_ticket` (`local_gateway.rs:493`) дублирует `parse_ticket_url` (`ws_bridge.rs:218`).
   - Двойной `#[allow(dead_code)]` в `connection_state.rs:105-106`.
   - `gateway.rs` (477 строк, старый `hermes serve:8642`) сосуществует с боевым `local_gateway.rs` (динамический порт `55xxx` + `gateway.sock`). Два несовместимых жизненных цикла!
4. **Хрупкий dev-скрипт `scripts/dev-hermes-ui.sh`:**
   - Если Vite не поднялся за 60с, скрипт молча запускает Tauri на мёртвый `:5174`.
   - `trap` убивает только родительский `npm`, потенциально оставляя дочерний `vite` висеть.
5. **Рассинхрон документации:**
   - `docs/reports/SPIKE1_STATUS.md` заявляет «100% ready», тогда как `docs/reports/AUDIT_FULL_2026-12-11.md` фиксирует «H1: Setup hangs: Hermes gateway is not connected» и отсутствие подтверждённого прогона.
   - **`docs/reports/SPIKE1_RESULT.md` до сих пор отсутствует** (нет скрина живого чата + транскрипта WS-кадров + чистого `poseidon-ui.log`).
   - `docs/EPOCH_3_STATUS.md`, `EPOCH_3_PLAN.md`, `MIGRATION_PLAN.md`, `UPSTREAM.md` устарели и противоречат коду.

---

## 5. Безопасность и готовность к релизу (🟡 P2)

1. `src-tauri/tauri.conf.json`: `"withGlobalTauri": true` и `'unsafe-inline'` в CSP (релизный блокер).
2. `configs/tauri.hermes-dev.json`: `"csp": null` — строго изолировать от прод-сборки.
3. `src-tauri/capabilities/default.json`: лишние разрешения `shell:allow-open` (используется `open::that`) и `core:event:allow-emit`.
4. `src-tauri/build.rs`: нет Tauri App Manifest / гранулярных ACL на собственные команды.
5. `local_gateway.rs:362`: `uuid_v4_simple()` использует `SystemTime::now().as_nanos()` вместо CSPRNG (`uuid` / `getrandom`).
6. **Windows-паритет:** вся боевая логика (`local_gateway.rs`, `ws_bridge.rs`, `hermes_api_local`) спрятана под `#[cfg(unix)]` — на Windows компилируются только заглушки.
7. **Нет измерений baseline Electron** (`docs/METRICS.md`, `ADR-011`).

---

## 6. Вердикт

Архитектурное направление (**Tauri v2 + `initialization_script` + синхронный `PoseidonWebSocket`-шим + многосессионный Rust `WsBridge`**) — правильное и жизнеспособное. Но за период 22 ноября – 11 декабря кодовая база накопила критические регрессии: **CI красный на всех 3 ОС**, **`allow_port` обходится из рендерера**, **`get_connection` и `hermes_api` штормят Python-подпроцессами**, а **ручной HTTP/1.1 клиент и ручной 652-строчный JS-мост** стали источником хрупких багов.

**Переход к единому плану разработки зафиксирован в `docs/DEVELOPMENT_PLAN_V2.md`.**
