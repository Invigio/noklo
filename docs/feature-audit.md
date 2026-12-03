# Tallyo: audyt funkcji (2026-12-03)

Porównanie Tallyo 0.2.1 z ~20 podobnymi narzędziami i lista pomysłów, których nie ma nikt.
Czas = szacunek dla jednej osoby z Claude Code.

## 0. Co już mamy (i czego konkurencja zwykle nie ma)

Tallyo jest mocny tam, gdzie inni są słabi:
- **Windows + macOS + Linux w jednej apce.** Prawie wszystkie konkurencyjne GUI to tylko macOS (CodexBar, Token Bar, TokenBar, Tokcat, ClaudeBar, Usage4Claude). Na Windows są tylko małe aplikacje do jednego narzędzia (costats, claudeusagewin, Pinch).
- **Ceny historyczne** (dzień po dniu). Nikt inny tego nie ma: ccusage, tokscale i CodexBar liczą po dzisiejszej cenie.
- **Projekty z folderami**, zakresy dat z porównaniem, 20 języków, 24 waluty, mini okno.
- **Ostrzeżenie o tempie z „o ile wcześniej”** i powiadomienie o odnowieniu.
- Progi 80/95 % limitu, budżety dzienne i miesięczne, autostart, CSV.

Najsłabsze punkty: **tylko 3 źródła** (ccusage ma ~20, tokscale ~70, CodexBar ~115) i **brak otwarcia na inne narzędzia** (CLI, statusline, API).

---

## 1. Krytyczne: znika historia starsza niż 30 dni

`src-tauri/src/engine.rs:262` → `c.retain(|k, _| seen.contains(k))`.
Claude Code domyślnie kasuje swoje logi po 30 dniach (`cleanupPeriodDays`). Gdy plik znika z dysku, Tallyo wyrzuca go z cache. Widoki „Rok” i „Całość” po cichu się kurczą, a koszty projektów spadają.

- **Poprawka:** archiwum. Zdarzenia plików, które zniknęły, zostają w `cache` (np. z flagą `gone: true`) albo trafiają do osobnego `archive.json` / SQLite.
- Dodać w Ustawieniach: „Zachowuj historię po usunięciu logów” (domyślnie włączone) i „Wyczyść archiwum”.
- Claude-Code-Usage-Monitor robi to samo (opcjonalny lokalny „warehouse”), więc ludzie tego potrzebują.
- **Czas:** 2–4 h z testem.

---

## 2. Czego mamy mniej niż konkurencja

### 2a. Więcej źródeł (największa luka)
Kolejność według zysku do wysiłku:
1. **Gemini CLI**: lokalne pliki JSON czatów w `~/.gemini/tmp/…`. Limity przez OAuth Gemini CLI (tak robi CodexBar). Masz już folder `~/.gemini`, więc łatwo. **~4 h.**
2. **OpenCode**: lokalne logi/SQLite. ccusage, tokscale i Token Bar to obsługują. **~3 h.**
3. **GitHub Copilot CLI**: lokalne logi; limity przez device flow GitHuba (wewnętrzne API, może się psuć). **~4–6 h.**
4. **Amp, Droid, Qwen, Kimi, Kiro**: jeden wzorzec na każdy, gdy kolektor jest generyczny. **~2 h każdy.**
5. **Cursor**: najtrudniejszy (brak stabilnego logu, ciasteczka przeglądarki). Odłożyć.

Warto najpierw zrobić z `collectors.rs` system „wtyczek”: jeden plik = jedno narzędzie z `files()` i `parse()`. Tak samo dla `limits.rs`.

### 2b. Limity bez logowania OAuth (Claude statusline)
Claude Code przekazuje oficjalne `rate_limits` do skryptu statusline. ccburn i Claude-Code-Usage-Monitor tak je czytają, bez żadnych zapytań do API.
- Tallyo może zainstalować mały statusline (jednym przyciskiem), który zapisuje te dane do pliku, a Tallyo je czyta.
- Plusy: działa nawet przy wygasłym logowaniu (koniec z „Refresh sign-in”), zero ryzyka dla tokena, dane co kilka sekund zamiast co 1–3 min.
- Bonus: ten sam statusline pokazuje w terminalu Claude „5h 62 % · tydz. 40 % · dziś 12 zł”.
- **Czas:** ~4 h.

### 2c. Otwarcie na inne narzędzia
- **CLI `tallyo`**: `tallyo today`, `tallyo limits --json`. CodexBar ma `codexbar cost` i `codexbar serve`; dzięki temu ludzie zrobili integracje ze Stream Deckiem, tmux, SketchyBar, KDE, GNOME, a nawet wyświetlaczem ESP32.
- **Plik stanu JSON** (`state.json`) nadpisywany atomowo przy każdej zmianie. Najtańsza wersja tego samego (Claude-Code-Usage-Monitor ma `--write-state`). **~1 h.**
- **Lokalny endpoint HTTP** tylko na 127.0.0.1, wyłączony domyślnie (README obiecuje „żadnego otwartego portu”, więc tylko opt-in).

### 2d. Wizualizacje i tray
- **Ikona w trayu z liczbą lub pierścieniem %** najciaśniejszego limitu (costats, Claude Usage Tray). Dziś ikona jest stała. **~3 h.**
- **Wykres spalania limitu w czasie** (burndown). Tallyo już zbiera próbki `add_samples` w `limits.rs`, więc dane są, brakuje tylko wykresu. **~3 h.**
- **Roczny wykres w stylu GitHub contributions** (tokscale, Tokcat). Obecna „heatmapa rytmu” pokazuje tylko 7×24 z 30 dni. **~2 h.**
- **Karta do udostępnienia** (PNG: „Listopad: 1,2 mld tokenów, $3 400 w cenach API”). Tokscale ma odznaki SVG i ranking.

### 2e. Powiadomienia
- **Konfigurowalne progi** (dziś stałe 80 i 95 % w `lib.rs:205`).
- **„Wykorzystaj albo stracisz”**: tygodniowy limit odnawia się za 6 h, a zostało 70 % (CodexBar).
- **Awarie dostawców**: plakietka, gdy status.anthropic.com / status.openai.com zgłasza incydent (CodexBar). Wyjaśnia „czemu Claude nie działa”.
- **Globalny skrót** do mini okna (costats ma Ctrl+Alt+U).

### 2f. Wiele komputerów i kont
- **Łączenie danych z kilku komputerów**: wskazujesz folder synchronizowany (OneDrive, Syncthing), każda maszyna dopisuje swój plik, Tallyo pokazuje sumę i podział na maszyny (tokscale `--group-by machine`).
- **Kilka kont Claude/Codex** (praca + prywatne), osobne limity dla każdego.

---

## 3. Czego nie ma nikt (nasza szansa)

1. **Opłacalność planu (ROI).** Wpisujesz plan (np. Max $200). Tallyo pokazuje: „W tym miesiącu zużyłeś $1 840 w cenach API = 9,2× wartości planu”. Plus doradca: „Przez 3 miesiące nie przekroczyłeś 30 % limitu Max 20×, Max 5× by wystarczył (oszczędność $100/mies.)”. Konkurencja pokazuje koszt API, ale nikt nie porównuje go z abonamentem. **~4 h.**
2. **Doradca przełączania narzędzi.** „Claude 5h: 94 %, Codex: 12 %. Przełącz się na Codex na 1 h 20 min.” Tallyo jako jedyny widzi limity trzech narzędzi naraz, więc może to policzyć. **~2 h.**
3. **Planer okna 5-godzinnego.** Okno startuje od pierwszej wiadomości. Tallyo zna Twój rytm pracy (heatmapa), więc może powiedzieć: „Zaczynasz zwykle o 9:00. Wyślij coś o 7:00, a limit odnowi się o 12:00, w środku dnia”. Opcjonalne przypomnienie. **~3 h.**
4. **Wykrywanie pętli i anomalii.** Alert, gdy sesja pali tokeny szybko bez wiadomości od użytkownika (agent w pętli) albo gdy dzisiejszy koszt to 3× średnia. Plus: sesja blisko pełnego kontekstu (przed auto-kompakcją). **~4 h.**
5. **Raport dla klienta (freelancerzy).** Projekt → PDF/CSV za miesiąc: tokeny, koszt w cenach API, szacowany czas pracy agenta (z odstępów między wpisami, jak WakaTime). Gotowe do faktury. **~5 h.**

Mniejsze pomysły:
- **Tygodniowe podsumowanie** jako powiadomienie w poniedziałek: najdroższy projekt, model, porównanie z poprzednim tygodniem.
- **Wskaźnik skuteczności cache** per projekt z podpowiedzią („ten projekt ma 20 % trafień cache, reszta 85 %”).
- **Analiza sesji**: ile wywołań narzędzi, jakie (Edit, Bash, Read), subagenci, najdroższe sesje. Dane są w tych samych logach JSONL.
- **Notatki i tagi do dni lub projektów** („tu był refaktor auth”), widoczne na wykresie.
- **Prognoza miesiąca** w walucie z przedziałem („$1 600–$2 100”), nie jedną liczbą.

---

## 4. Jakość i dystrybucja

- **Automatyczna aktualizacja** (Tauri updater: pobiera i instaluje), dziś jest tylko link do strony. **~3 h** + klucz podpisu.
- **Podpisywanie kodu** (SmartScreen i Gatekeeper straszą nowych użytkowników). Koszt certyfikatu, nie czasu.
- **winget / Scoop / Homebrew cask**: większość konkurencji jest w Homebrew. **~1 h każdy.**
- **Języki RTL** (arabski, hebrajski): już w backlogu.
- **Dostępność**: czytniki ekranu na wykresach (tekstowa alternatywa), nawigacja klawiaturą w kalendarzu.

---

## 5. Proponowana kolejność

| # | Co | Czas | Dlaczego teraz |
|---|---|---|---|
| 1 | Archiwum historii (pkt 1) | 2–4 h | Użytkownicy tracą dane już dziś |
| 2 | Limity Claude ze statusline (2b) | ~4 h | Usuwa problem wygasłego logowania |
| 3 | Gemini CLI + OpenCode (2a) | ~7 h | Największa luka względem konkurencji |
| 4 | ROI planu + doradca przełączania (3.1, 3.2) | ~6 h | Unikalne, dobre na README i posty |
| 5 | Ikona tray z % + burndown (2d) | ~6 h | Dane już są, widać od razu |

Potem: `state.json` + CLI, konfigurowalne progi, wiele komputerów.

## Źródła

- [CodexBar](https://github.com/steipete/CodexBar)
- [tokscale](https://github.com/junhoyeo/tokscale)
- [ccusage](https://github.com/ryoppippi/ccusage)
- [Claude-Code-Usage-Monitor](https://github.com/Maciek-roboblog/Claude-Code-Usage-Monitor)
- [ccburn](https://github.com/mscharley/ccburn)
- [costats](https://github.com/fmdz387/costats)
- [claudeusagewin](https://github.com/sr-kai/claudeusagewin)
- [Token Bar](https://github.com/ManuOtel/token-bar)
- [Tokcat](https://github.com/handlecusion/tokcat)
- [TokenBar](https://tokenbar.nyanako.com/)
- [usage (aqua5230)](https://aqua5230.github.io/usage/)
- [agentusage / vct / CodeBurn / Agentlytics](https://github.com/Ardakilic/codeburn)
- [Prośby użytkowników o śledzenie zużycia](https://claudeissues.com/issue/47287-feature-request-add-usage-transparency-and-historical-usage-tracking-in-claude-c)
