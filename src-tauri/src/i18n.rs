//! Strings used by the native side (tray, notifications, dialogs). The UI has its own dictionary in renderer/i18n.js.

pub fn t(lang: &str, key: &str) -> &'static str {
    let pl = lang == "pl";
    match key {
        "tray.show" => if pl { "Pokaż Token Tracker" } else { "Show Token Tracker" },
        "tray.mini" => if pl { "Mini okno na wierzchu" } else { "Mini window on top" },
        "tray.autostart" => if pl { "Uruchamiaj razem z systemem" } else { "Start with the system" },
        "tray.quit" => if pl { "Zamknij" } else { "Quit" },
        "tray.today" => if pl { "Dziś" } else { "Today" },
        "tokens" => if pl { "tokenów" } else { "tokens" },
        "kind.5h" => if pl { "limit 5-godzinny" } else { "5-hour limit" },
        "kind.weekly" => if pl { "limit tygodniowy" } else { "weekly limit" },
        "kind.monthly" => if pl { "limit miesięczny" } else { "monthly limit" },
        "kind.daily" => if pl { "limit dzienny" } else { "daily limit" },
        "kind.span" => if pl { "limit" } else { "limit" },
        "notify.used" => if pl { "zużyty w" } else { "used" },
        "notify.renews" => if pl { "Odnowi się" } else { "Renews" },
        "notify.renewed" => if pl { "odnowiony" } else { "renewed" },
        "notify.renewedBody" => if pl { "Możesz znowu pracować pełną parą." } else { "You are back to full speed." },
        "notify.budget.day" => if pl { "Przekroczony budżet dzienny" } else { "Daily budget exceeded" },
        "notify.budget.month" => if pl { "Przekroczony budżet miesięczny" } else { "Monthly budget exceeded" },
        "notify.spent" => if pl { "Wydane" } else { "Spent" },
        "notify.budget" => if pl { "przy budżecie" } else { "with a budget of" },
        "dialog.saveCsv" => if pl { "Zapisz CSV" } else { "Save CSV" },
        _ => "",
    }
}
