# Projekt: więcej narzędzi AI w Tallyo (etap A: tylko lokalne)

Data: 2026-12-03 · Wersja docelowa: 0.3.0 beta

## 1. Po co

Właściciel używa tylko Antigravity, Claude Code i Codex. Chce wystawić Tallyo na GitHubie jako ciekawy projekt.
Dziś Tallyo obsługuje 3 narzędzia, a konkurencja: ccusage ok. 20, tokscale ok. 70, CodexBar ok. 115.
Cel: dodać wszystko, co da się odczytać **lokalnie**, żeby Tallyo był najpełniejszym narzędziem na Windows/macOS/Linux, które nie wysyła danych i nie wymaga kluczy.

## 2. Cele, nie-cele, anty-cele

**Cele**
- Rejestr narzędzi: jedno miejsce w kodzie opisuje narzędzie (id, nazwa, kolor, czytnik logów, opcjonalnie czytnik limitów, status). Reszta aplikacji (silnik, limity, tray, powiadomienia, UI, ustawienia) bierze listę z rejestru.
- Zużycie (tokeny, koszt, model, projekt, sesja) dla ok. 15 nowych agentów z lokalnych logów (lista w pkt 5).
- Limity planów dla nowych narzędzi tylko tam, gdzie dane leżą lokalnie albo w pliku logowania samego narzędzia (pkt 6).
- Każde nowe narzędzie ma testy na przykładowych plikach.

**Nie-cele (na później albo nigdy)**
- Platformy API na klucz (OpenRouter, OpenAI, Anthropic Console…). To etap B, osobny projekt.
- Ciasteczka przeglądarki (Cursor, Windsurf web, Perplexity…). Nigdy.
- Cursor i Windsurf w ogóle (brak stabilnych lokalnych logów zużycia).
- Archiwum historii po skasowaniu logów (osobna poprawka, opisana w `docs/feature-audit.md` pkt 1).

**Anty-cele (porażka, nawet jeśli „działa”)**
- Zepsute lub zmienione liczby dla Antigravity, Claude Code i Codex.
- Tallyo cokolwiek zapisuje w plikach innych narzędzi, blokuje je (np. SQLite) albo uruchamia logowanie.
- Nowy sekret przechowywany przez Tallyo albo token wysłany gdziekolwiek poza jego własnego dostawcę.
- Interfejs zapchany narzędziami, których użytkownik nie ma.
- Wolniejszy start albo skanowanie u kogoś, kto ma tylko 3 stare narzędzia.
- Zgadywany format logów podany jako pewny. Narzędzie, którego formatu nie da się ustalić ze źródeł, zostaje pominięte.

## 3. Ograniczenia

- Trzy systemy: Windows, macOS, Linux. Ścieżki dla każdego (plus zmienne środowiskowe, które narzędzia honorują).
- Tylko odczyt. SQLite otwierany jako `?mode=ro&immutable=1` albo z kopii, gdy plik jest zablokowany. Błąd odczytu = zachowaj poprzednie dane i spróbuj przy następnym skanie (tak jak dziś).
- Dla narzędzia, którego nie ma na dysku, koszt skanu to kilka wywołań `stat`.
- Identyfikatory narzędzi `antigravity`, `claude`, `codex` się nie zmieniają (ustawienia, przypięte limity, cache i CSV użytkowników).
- Cache (`cache-v4.json`) dostaje nową wersję tylko jeśli zmienia się jego kształt. Stare narzędzia nie muszą być parsowane od nowa.
- Ustawienia istniejących użytkowników: nowe narzędzia są dopisywane na koniec listy `tools` (widoczne), bez zmiany kolejności starych.
- Nazwy narzędzi to nazwy własne, nie tłumaczymy ich. Nowe teksty UI muszą być w 20 językach (brak = angielski, ale CI sprawdza klucze).
- Właściciel nie ma żadnego z nowych narzędzi. Testy opierają się na formatach z otwartego kodu tokscale i ccusage (MIT). Kodu nie kopiujemy, tylko wiedzę o formatach. W README dziękujemy obu projektom.

## 4. Rozważone podejścia (wybrane: A)

| | Co | Za | Przeciw |
|---|---|---|---|
| **A (wybrane)** | Tylko lokalne logi i pliki logowania narzędzi | Zgodne z „lokalnie i prywatnie”, bez nowych sekretów, ok. 15 narzędzi | Bez Cursora i platform API; brak prawdziwych danych do testów |
| B | A + platformy API z kluczem w sejfie systemowym | +ok. 10 dużych platform | Nowy rodzaj danych (saldo konta), przechowywanie kluczy. Odłożone jako osobny etap |
| C | A + B + ciasteczka przeglądarki | Cursor i inne | Na Windows Chrome nie pozwala czytać ciasteczek innym programom; wygląda jak malware. Odrzucone |

Właściciel wybrał A teraz, B jako kolejny projekt.

## 5. Nowe narzędzia: zużycie

Status w rejestrze: `stable` (stare 3) albo `beta` (wszystkie nowe, z odznaką „beta” w UI i w README: „sprawdzone na formatach z dokumentacji, nie na prawdziwych danych”).

| id | Narzędzie | Gdzie (główne ścieżki) | Format | Uwagi |
|---|---|---|---|---|
| `gemini` | Gemini CLI | `$GEMINI_CLI_HOME` lub `~/.gemini/tmp/*/chats/*.json`, `session-*.jsonl` | JSON / JSONL | Uwaga: `~/.gemini` dzieli z Antigravity, ale Antigravity czyta `antigravity*`, więc bez kolizji. Projekt to hash; nazwa projektu, jeśli da się ją ustalić z plików Gemini, inaczej „(nieznany)” |
| `qwen` | Qwen Code | `~/.qwen/…` | jak Gemini (fork) | Do potwierdzenia ze źródeł |
| `opencode` | OpenCode | `~/.local/share/opencode/opencode*.db`, stare `storage/message/*.json` | SQLite / JSON | Deduplikacja po `id` (forki sesji kopiują historię) |
| `copilot` | GitHub Copilot CLI | `$COPILOT_HOME` lub `~/.copilot/session-state/*/events.jsonl`, `otel/**/*.jsonl` | JSONL | tokscale i ccusage różnią się co do plików, budowniczy ustala ze źródeł obu |
| `droid` | Factory Droid | `~/.factory/sessions/*.settings.json` + `*.jsonl` | JSON + JSONL | Sumy w settings są skumulowane i nadpisywane; rozkład na odpowiedzi jak w tokscale |
| `pi` | Pi (+ Oh My Pi) | `~/.pi/agent/sessions/**/*.jsonl`, `~/.omp/agent/sessions/**` | JSONL | `reasoning` zawiera się w `output`, nie dodawać drugi raz |
| `kimi` | Kimi CLI / Kimi Code | `~/.kimi/sessions/**/wire.jsonl`, `~/.kimi-code/sessions/**/wire.jsonl` | JSONL | Dwa warianty formatu, deduplikacja po `message_id` |
| `cline` | Cline | VS Code `globalStorage/saoudrizwan.claude-dev/tasks/*`, `~/.cline/data/sessions` | JSON | Także w VS Code Insiders, VSCodium, Cursor, Windsurf (ich `globalStorage`) |
| `roo` | Roo Code | `globalStorage/rooveterinaryinc.roo-cline/tasks/*` | JSON | Ten sam format co Cline |
| `kilo` | Kilo Code | `globalStorage/kilocode.kilo-code/tasks/*`, `~/.local/share/kilo/kilo.db` | JSON / SQLite | |
| `goose` | Goose | `%APPDATA%\Block\goose\data\sessions\sessions.db`, `~/.local/share/goose/sessions/sessions.db` | SQLite | |
| `grok` | Grok CLI | `$GROK_HOME` lub `~/.grok/sessions/*/*/updates.jsonl` | JSONL | Sumy skumulowane → różnice |
| `amp` | Amp | `~/.local/share/amp/…` | do ustalenia | Pominąć, jeśli natywnego formatu nie da się ustalić (tokscale czyta własną kopię) |
| `kiro` | Kiro | `~/.kiro/sessions/cli/*`, `kiro-cli/data.sqlite3`, `%APPDATA%\Kiro` | JSON / SQLite | |
| `zed` | Zed Agent | `%LOCALAPPDATA%\Zed\threads\threads.db` itd. | SQLite | |

Mux i Crush: tylko jeśli źródła jasno pokazują, gdzie są tokeny. Inaczej pominięte i wpisane do README jako „planowane”.

**Ceny:** nowe modele (Gemini, Qwen, GLM, Kimi, Grok…) wycenia ten sam mechanizm co dziś (LiteLLM + OpenRouter + historia). Model bez ceny dostaje istniejącą odznakę „szac.”. Gdy log podaje własny koszt (OpenCode, Pi), ignorujemy go, żeby wszystko było liczone jedną metodą.

## 6. Nowe narzędzia: limity

Tylko bez nowego logowania i bez zapisywania czegokolwiek:

| Narzędzie | Skąd | Uwagi |
|---|---|---|
| Gemini CLI | Plik logowania Gemini CLI (`~/.gemini/oauth_creds.json`) + endpoint kwot Google Code Assist | Tak jak przy Claude: nie odświeżamy tokena sami. Wygasły token = komunikat „uruchom `gemini`” |
| Copilot | Token, który Copilot CLI już ma lokalnie, + wewnętrzne API GitHuba | Tylko jeśli token jest czytelny z plików Copilota bez nowego logowania. Inaczej bez limitów |

Limity pozostałych narzędzi: nie w tym etapie. Uruchamianie cudzych CLI (`amp usage`, `kiro-cli /usage`) odrzucone: drogie, może prosić o logowanie.

## 7. Jak to zbudować

**Rejestr (Rust).** Nowy moduł `src-tauri/src/tools.rs` z listą `Tool { id, name, color: (jasny, ciemny), status, files: ListFn, parse: ParseFn, limits: Option<(SourceFn, interwał)> }`. Z niej korzystają:
- `collectors::sources()` (dziś `collectors.rs:380`),
- `Limits::new` (dziś lista na sztywno w `limits.rs:514`),
- `TOOL` w `lib.rs:28` (tray, powiadomienia),
- domyślne `tools` w `engine.rs:123` + dopisywanie brakujących przy wczytaniu ustawień,
- obserwator plików `watch_logs` (`lib.rs:580`): obserwuje korzenie wszystkich narzędzi, które istnieją; co kilka minut sprawdza, czy nie pojawił się nowy.

Nowa komenda `get_tools` zwraca listę (id, nazwa, kolory, status, czy wykryto na dysku).

**Czytniki.** `collectors.rs` dzielimy na katalog `collectors/` z jednym plikiem na narzędzie (`claude.rs`, `codex.rs`, `antigravity.rs`, `gemini.rs`…) i wspólnym `mod.rs` (`walk`, `parse_ts`, ścieżki domowe, otwieranie SQLite tylko do odczytu, pomocnik do „sum skumulowanych → różnice”). Każdy czytnik zwraca to samo `Parsed { events, meta }` co dziś.

**UI.**
- `APPS` w `app.js:6`, mapa kolorów w `app.js:659` i zmienne `--ag/--cl/--cx` budowane z `get_tools`. Zmienne CSS stare zostają (używa ich wiele elementów nienależących do narzędzi), nowe narzędzia dostają `--tool-<id>`.
- Paleta: 18 odróżnialnych kolorów, sprawdzonych w jasnym i ciemnym motywie (kontrast z tłem ≥ 3:1).
- Narzędzia bez danych dalej są ukryte automatycznie (dziś już tak jest), więc użytkownik z 3 narzędziami widzi to samo co teraz.
- Ustawienia → Narzędzia: wszystkie z rejestru; najpierw wykryte, potem „nie znaleziono na tym komputerze” (wyszarzone, zwinięte pod „Pokaż wszystkie obsługiwane”). Odznaka „beta” przy nowych.
- `defaultPinned` (`app.js:891`): nowe narzędzia z limitami przypięte domyślnie na Przeglądzie tylko, jeśli użytkownik ich używa.
- Przycisk „Odśwież logowanie” (dziś tylko Claude) uogólniony: rejestr może podać komendę do uruchomienia w terminalu (`gemini`).

**Projekty.** Gdy log ma katalog roboczy, projekt = nazwa folderu (jak dziś). Gdy nie ma (Gemini hash, Amp, Droid), projekt pusty = istniejąca grupa „bez projektu”.

**Sesje.** Widok Sesje dostaje nowe narzędzia, jeśli czytnik umie podać `Session` (kontekst, okno). Gdy nie umie, sesja bez paska kontekstu.

## 8. Testy i weryfikacja

- Każdy czytnik: test jednostkowy w Rust na przykładowych plikach w `src-tauri/tests/fixtures/<id>/`, zbudowanych według formatów ze źródeł tokscale/ccusage. Testy sprawdzają: tokeny, model, czas, projekt, deduplikację, plik uszkodzony/w trakcie zapisu.
- Test regresji: liczby dla Claude, Codex i Antigravity na istniejących testach bez zmian (`npm test`).
- Test rejestru: każde id unikalne, każdy kolor istnieje, ustawienia starego użytkownika po wczytaniu mają nowe narzędzia na końcu.
- Test wydajności: skan bez żadnego nowego narzędzia na dysku nie wolniejszy niż dziś o więcej niż 5 ms.
- `npm run test:stress` 34/34 dalej przechodzi.
- Ręcznie: prawdziwe dane właściciela (3 narzędzia) wyglądają tak samo przed i po.

## 9. Dokumentacja i wydanie

- README: tabela „Skąd są liczby” rozszerzona o nowe narzędzia z kolumną „sprawdzone na: prawdziwych danych / formacie z dokumentacji”. Podziękowania dla tokscale i ccusage. Prośba o zgłoszenia z prawdziwymi plikami (zanonimizowanymi).
- Szablon zgłoszenia na GitHubie „Narzędzie liczy źle” z instrukcją, jak wyciąć fragment logu bez treści rozmów.
- CHANGELOG i `AI_HANDOFF.md` zaktualizowane. Wersja 0.3.0 beta.

## 9a. Decyzje po recenzji (decyzje projektanta, do sprawdzenia przez właściciela)

1. **Wiele projektów i sesji w jednym pliku** (OpenCode, Goose, Zed, Kiro, Kilo trzymają wszystko w jednej bazie SQLite). `Parsed` dostaje to w sposób zgodny wstecz: projekt może być podany na zdarzeniu (opcjonalne pole na końcu `Event` z `#[serde(default)]`, puste = projekt z `Meta`), a `Meta` dostaje opcjonalną listę `sessions` obok dzisiejszego `session`. Stary `cache-v4.json` wczytuje się bez zmian, więc Claude, Codex i Antigravity nie są parsowane od nowa. Jeśli serde nie pozwoli na to w strukturze krotkowej, budowniczy wybiera inny kształt, który spełnia ten sam warunek, albo podnosi wersję cache i mierzy czas pełnego przeparsowania (akceptowalne, jeśli < 10 s na danych właściciela).
2. **JetBrains AI wypada z tego etapu.** Miałby tylko limity bez logów zużycia, a to wymaga osobnego trybu „narzędzie tylko z limitami” w rejestrze i UI. Trafia do README jako „planowane”. `files`/`parse` w `Tool` zostają obowiązkowe.
3. **SQLite w trakcie zapisu.** Kopiujemy `.db` razem z `-wal` i `-shm` do folderu tymczasowego Tallyo i czytamy kopię (bez `immutable=1`, żeby WAL był uwzględniony). Źródła SQLite skanujemy najwyżej co 30 s, nawet gdy plik zmienia się częściej. Pełne przeczytanie bazy przy każdej zmianie jest akceptowalne. Odczyt przyrostowy (kursor po id wiersza) tylko, jeśli pomiar na syntetycznej bazie 100 tys. wiadomości pokaże więcej niż 300 ms na skan.
4. **Nowe narzędzia traktowane jak stare wszędzie:** budżety, alerty, tray, powiadomienia, CSV. To prawdziwe zużycie użytkownika. Bez przełącznika „wyklucz betę”. Odznaka „beta” jest jedynym rozróżnieniem.
5. **Tokeny do limitów Gemini i Copilota czytane automatycznie**, tak jak dziś tokeny Claude i Codex. Ustawienia → Narzędzia mają przy każdym narzędziu z limitami przełącznik „Pobieraj limity” (domyślnie włączony). README opisuje, który plik jest czytany i dokąd idzie token.

## 10. Zostawione budowniczemu

- Dokładne pola i deduplikacja dla każdego narzędzia (z kodu tokscale `crates/tokscale-core/src/sessions/*.rs` i adapterów ccusage). Gdy oba źródła się różnią, budowniczy wybiera nowsze i zapisuje decyzję w komentarzu przy czytniku.
- Konkretne kolory palety.
- Kolejność dodawania narzędzi (sugestia: najpierw rejestr i przeniesienie starych 3 bez zmiany wyników, potem narzędzia o najlepiej opisanym formacie: Gemini, OpenCode, Pi, Kimi, Droid; na końcu SQLite: Goose, Zed, Kiro, Kilo).
- Które narzędzia ostatecznie odpadają (z powodu nieznanego formatu). Lista trafia do README jako „planowane”.
