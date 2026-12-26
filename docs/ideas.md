# Tallyo: wszystkie pomysły (stan na 2026-12-07)

Jedna lista wszystkiego, co padło w audycie (`docs/feature-audit.md`) i w pracy nad 0.3.0.
Czas = szacunek dla jednej osoby z Claude Code. Status: ✅ zrobione, 🔴 do naprawy, ⬜ otwarte.

## 0. Do naprawy najpierw

| Status | Co | Gdzie | Czas |
|---|---|---|---|
| ✅ | **Znika historia starsza niż 30 dni.** Naprawione 2026-12-07: zużycie usuniętych logów zostaje (`CacheEntry.gone`), przełącznik i „Wyczyść archiwum” w Ustawieniach → Twoje dane. Claude Code kasuje logi po 30 dniach, a Tallyo wyrzuca z cache każdy plik, którego już nie ma. „Rok” i „Całość” po cichu maleją. Poprawka: archiwum usuniętych logów, w Ustawieniach „Zachowuj historię po usunięciu logów” (domyślnie wł.) i „Wyczyść archiwum”. | `src-tauri/src/engine.rs:271` `c.retain(\|k, _\| seen.contains(k))` | 2–4 h |

## 1. Więcej narzędzi

| Status | Co |
|---|---|
| ✅ | Rejestr narzędzi „jeden plik = jedno narzędzie” (`tools.rs`, `collectors/*.rs`). |
| ✅ | Gemini CLI, Qwen Code, OpenCode, Pi, Kimi, Droid, Copilot CLI, Grok, Amp, Cline, Roo Code, Kilo Code, Goose, Zed, Mux, Kiro CLI (0.3.0 beta). |
| ✅ | Limity Gemini CLI i Copilota. |
| ✅ | Cursor (local `state.vscdb`, bez ciasteczek), Claude Desktop Cowork (`.claude/projects/**/*.jsonl`), Windsurf (limity z `cachedPlanInfo`, bez ciasteczek). |
| ⬜ | Windsurf, Crush (tylko koszt), Kiro IDE (brak liczby tokenów), JetBrains AI (tylko limity). |
| ⬜ | Etap B: platformy z kluczem API (OpenAI, Anthropic Console, OpenRouter itd.). Odrzucone na zawsze: ciasteczka przeglądarki (etap C). |

## 2. Limity i logowanie

| Status | Co | Czas |
|---|---|---|
| ✅ | **Limity Claude ze statusline.** Claude Code podaje `rate_limits` skryptowi statusline. Mały statusline instalowany jednym przyciskiem zapisuje je do pliku. Bez OAuth, koniec z „Refresh sign-in”, dane co kilka sekund. Bonus: „5h 62 % · tydz. 40 % · dziś 12 zł” w terminalu. Niesprawdzone w kodzie Claude Code (wiem z ccburn i Claude-Code-Usage-Monitor). | ~4 h |
| ✅ | Odświeżanie tokenu Gemini w pamięci (bez zapisu na dysk, bez wkompilowanych sekretów). | |
| ⬜ | Limity Copilota także przy tokenie w systemowym sejfie (dziś tylko zwykły plik). | |
| ✅ | Kilka kont Claude/Codex (praca + prywatne), osobne limity (`ToolProfile`, folder picker). | |

## 3. Otwarcie na inne programy

| Status | Co | Czas |
|---|---|---|
| ✅ | Plik `state.json` nadpisywany atomowo przy każdej zmianie. | ~1 h |
| ✅ | CLI `tallyo today`, `tallyo limits --json` (CodexBar ma tak integracje ze Stream Deckiem, tmux, SketchyBar). | |
| ⬜ | Lokalny endpoint HTTP tylko na 127.0.0.1, domyślnie wyłączony (README obiecuje brak otwartego portu). | |

## 4. Wykresy i tray

| Status | Co | Czas |
|---|---|---|
| ✅ | Ikona w trayu z liczbą lub pierścieniem % najciaśniejszego limitu. | ~3 h |
| ✅ | Wykres spalania limitu (burndown). Dane już są: `add_samples` w `limits.rs`. | ~3 h |
| ✅ | Roczny wykres w stylu GitHub contributions (Przegląd → Ostatnie 12 miesięcy). | ~2 h |
| ✅ | Karta PNG do udostępnienia (Ustawienia → Twoje dane → „Zapisz obraz”). | |
| ✅ | MacBook Pro Touch Bar Control Strip (`touchbar.rs`, flaga `--features mas`), podwójny pierścień w trayu (`5h` + `7d`), tekst w Menu Barze macOS, pigułka Notch HUD. | |

## 5. Powiadomienia

| Status | Co |
|---|---|
| ✅ | Własne progi zamiast stałych 80/95 % (`src-tauri/src/lib.rs:206`). |
| ✅ | „Wykorzystaj, zanim się odnowi”: limit tygodniowy lub miesięczny odnawia się w ciągu 6 h, a zostało ponad 50 % (opcja w Ustawieniach, domyślnie wył.). |
| ✅ | Awarie dostawców: status.claude.com, status.openai.com, githubstatus.com (tylko poważne, domyślnie wył.). Gemini: Google nie ma takiego API. |
| ✅ | Globalny skrót do mini okna (Ustawienia → Działanie, domyślnie brak). |
| ✅ | Tygodniowe podsumowanie w poniedziałek (od 9:00, domyślnie wł.). |

## 6. Czego nie ma nikt

| Status | Co | Czas |
|---|---|---|
| ✅ | **Opłacalność planu:** „$1 840 w cenach API = 9,2× planu Max” + podpowiedź tańszego planu. | ~4 h |
| ✅ | **Doradca przełączania:** „Claude 94 %, Codex 12 %, przejdź na Codex”. | ~2 h |
| ✅ | **Planer okna 5-godzinnego** (Limity, Claude Code i Codex): z mediany godziny startu w dni robocze. | ~3 h |
| ✅ | **Agent w pętli, alert `/compact` (≥82% kontekstu), `optimize.rs` („Gdzie uciekają tokeny” + podział abonament/API + doradca niższego planu), `git branch` w sesjach, `tallyo-cli check` i `tallyo-cli mcp`.** | ~4 h |
| ✅ | **Raport dla klienta:** projekt → CSV za wybrany okres, dzień po dniu z godzinami aktywności agenta. PDF: jeszcze nie. | ~5 h |
| ✅ | Skuteczność cache per projekt z podpowiedzią (gdy projekt ma o 15 pkt mniej niż reszta). | |
| ✅ | Analiza sesji: wywołania narzędzi (Claude Code, Codex), subagenci, najdroższe sesje (spośród 60 ostatnich). | |
| ✅ | Notatki do dni (dla projektu lub wszystkich), kropka na wykresie i treść w dymku. Tagi pominięte: notatka wystarcza. | |
| ✅ | Prognoza tygodnia i miesiąca jako przedział (25. i 75. percentyl dni z ostatnich 4 tygodni). | |

## 7. Wiele komputerów

| Status | Co |
|---|---|
| ✅ | Łączenie danych z kilku komputerów przez folder synchronizowany (OneDrive, Syncthing), lista maszyn w Ustawieniach (2026-12-07, `sync.rs`). Podział wykresów na maszyny: jeszcze nie. |

## 8. Jakość i dystrybucja

| Status | Co | Czas |
|---|---|---|
| ✅ | Automatyczna aktualizacja jednym kliknięciem z GitHub Releases — instalatory i Windows Portable (`updates.rs`, SHA-256 + opcjonalny Ed25519). | ~3 h + klucz |
| ⬜ | Podpisywanie kodu (SmartScreen, Gatekeeper). | koszt certyfikatu |
| ⬜ | winget / Scoop / Homebrew cask. | ~1 h każdy |
| ⬜ | Języki RTL (arabski, hebrajski). | |
| ⬜ | Dostępność: tekst zamiast wykresu dla czytników, klawiatura w kalendarzu. | |

## 9. Drobne rzeczy zostawione z 0.3.0

- Liczba wywołań w scalonej sesji może być zawyżona (Copilot z eksportem OTEL, migracja OpenCode z JSON do SQLite).
- ~~Wersja portable zostawia pusty folder `%LOCALAPPDATA%\tallyo\sqlite`~~ naprawione 2026-12-07 (pusty folder kopii jest usuwany).
- Kopie SQLite zablokowane przez system usuwane dopiero przy następnym starcie.
- Przewidywalna nazwa zapasowego folderu tymczasowego, gdy brak folderu cache.
- Copilot czyta tylko `config.json`.
- Kiro CLI: „reasoning” zawsze 0.
- Żaden nowy czytnik nie był sprawdzony na prawdziwych plikach (żadne z tych narzędzi nie jest tu zainstalowane).
- Nazwy limitów Copilota i id modeli Gemini nie są tłumaczone.

Ograniczenia, które recenzja świadomie zostawiła (do poprawy, gdy ktoś zgłosi):
- Powrót do starszej wersji wymusza pełne ponowne czytanie logów (wpis w CHANGELOG).
- Ponowne próby kopii SQLite bez odstępu; jeśli kopia się nie uda, zostają poprzednie dane.
- Klucze Qwen i Kimi w ostateczności biorą czas zmiany pliku, a Gemini nazwę pliku. Skopiowany lub przemianowany plik może się policzyć dwa razy.
- Gemini w trybie bez okna (headless) zawsze odejmuje tokeny cache. Ta ścieżka nie ma testu.
- Projekt Qwen pokazany jako nazwa folderu.
- Pi pomija część rekordów, więc może zaniżać.
- Copilot: która kopia sesji wygrywa, zależy od kolejności w HashMap (tylko etykieta projektu/modelu).
- Droid czyta zapis rozmowy dwa razy i nie ma limitu 128 MB (tylko wydajność).
- Copilot OTEL i Amp pomijają `total - (in + out)`.
- Grok: numer tury wpływa tylko na grupowanie.
- Cline, Roo, Kilo ignorują `deleted_api_reqs` (tak samo jak tokscale).
- Mux i Zed: sumy z całego życia wątku są przypisane do jednej chwili.
- Goose: wiersz w ledgerze z zerowym wejściem i wyjściem jest pomijany.
- Gemini: modele inne niż Pro/Flash mają osobne okno.
- Brak testu statusu `UNSUPPORTED_CLIENT` dla Gemini.
- Folder usunięty i utworzony ponownie jest obserwowany dopiero po `add_new` (co 5 min) lub ponownym skanie (20 s).

Pytania bez odpowiedzi (nie dało się sprawdzić bez prawdziwych danych albo to decyzja właściciela):
- Czy wysyłanie nagłówków klienta VS Code/Copilot Chat do wewnętrznego API `copilot_internal/user` jest zgodne z regulaminem GitHuba.
- Czy Antigravity CLI też zapisuje czaty w `~/.gemini/tmp` (wtedy Gemini mógłby liczyć je podwójnie; Gemini czyta tylko `tmp/*/chats` i pomija `antigravity*`).
- Jakość 20 tłumaczeń: sprawdzone jest tylko, że klucze istnieją.

## Proponowana kolejność

1. ~~Archiwum historii (pkt 0)~~ zrobione.
2. ~~Limity Claude ze statusline~~, ~~opłacalność planu + doradca~~, ~~tray z % + burndown~~, ~~`status.json` + `tallyo-cli`~~, ~~własne progi~~: zrobione 2026-12-07.
3. ~~„Wykorzystaj, zanim się odnowi”~~, ~~nietypowy dzień~~, ~~wykres roczny~~, ~~karta PNG~~, ~~`tallyo-cli` w paczkach~~: zrobione 2026-12-08.
4. ~~Planer 5 h~~, ~~raport dla klienta~~, ~~prognoza w przedziale~~, ~~podsumowanie tygodnia~~: zrobione 2026-12-08.
5. ~~Skuteczność cache~~, ~~analiza sesji~~, ~~globalny skrót~~: zrobione 2026-12-08.
6. ~~Awarie dostawców~~, ~~notatki do dni~~: zrobione 2026-12-08.
7. Następne: automatyczne aktualizacje (wymaga klucza do podpisu).
Uwaga: doradca nie podpowiada jeszcze tańszego planu (potrzebna historia szczytów z kilku miesięcy).
