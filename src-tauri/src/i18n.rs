//! Strings used by the native side (tray, notifications, dialogs). The UI has its own dictionary in renderer/i18n*.js.

/// Languages, in the order of the columns below. A language not here falls back to English.
pub const LANGS: [&str; 20] = ["en", "pl", "de", "es", "fr", "pt", "zh", "ja", "ko", "ru", "it", "nl", "tr", "uk", "id", "vi", "th", "hi", "zh-TW", "sv"];

const ROWS: &[(&str, [&str; 20])] = &[
    ("tray.show", ["Show Tallyo", "Pokaż Tallyo", "Tallyo anzeigen", "Mostrar Tallyo", "Afficher Tallyo", "Mostrar o Tallyo", "显示 Tallyo", "Tallyo を表示", "Tallyo 보기",
        "Показать Tallyo", "Mostra Tallyo", "Tallyo tonen", "Tallyo'yu göster", "Показати Tallyo", "Tampilkan Tallyo", "Hiện Tallyo", "แสดง Tallyo", "Tallyo दिखाएँ", "顯示 Tallyo", "Visa Tallyo"]),
    ("tray.mini", ["Mini window on top", "Mini okno na wierzchu", "Mini-Fenster im Vordergrund", "Ventana mini siempre visible", "Mini-fenêtre au premier plan", "Janela mini sempre visível", "置顶迷你窗口", "ミニウィンドウを前面に", "항상 위 미니 창",
        "Мини-окно поверх всех", "Mini finestra in primo piano", "Mini-venster bovenop", "Üstte mini pencere", "Міні-вікно поверх усіх", "Jendela mini di atas", "Cửa sổ mini luôn trên cùng", "หน้าต่างเล็กอยู่ด้านบน", "ऊपर मिनी विंडो", "置頂迷你視窗", "Minifönster överst"]),
    ("tray.autostart", ["Start with the system", "Uruchamiaj razem z systemem", "Mit dem System starten", "Iniciar con el sistema", "Lancer avec le système", "Iniciar com o sistema", "开机启动", "システムと一緒に起動", "시스템과 함께 시작",
        "Запускать вместе с системой", "Avvia con il sistema", "Starten met het systeem", "Sistemle başlat", "Запускати разом із системою", "Mulai bersama sistem", "Khởi động cùng hệ thống", "เริ่มพร้อมระบบ", "सिस्टम के साथ शुरू करें", "開機時啟動", "Starta med systemet"]),
    ("tray.quit", ["Quit", "Zamknij", "Beenden", "Salir", "Quitter", "Sair", "退出", "終了", "종료",
        "Выйти", "Esci", "Afsluiten", "Çık", "Вийти", "Keluar", "Thoát", "ออก", "बंद करें", "結束", "Avsluta"]),
    ("tray.today", ["Today", "Dziś", "Heute", "Hoy", "Aujourd’hui", "Hoje", "今天", "今日", "오늘",
        "Сегодня", "Oggi", "Vandaag", "Bugün", "Сьогодні", "Hari ini", "Hôm nay", "วันนี้", "आज", "今天", "Idag"]),
    ("tokens", ["tokens", "tokenów", "Tokens", "tokens", "tokens", "tokens", "token", "トークン", "토큰",
        "токенов", "token", "tokens", "token", "токенів", "token", "token", "โทเค็น", "टोकन", "token", "tokens"]),
    ("kind.5h", ["5-hour limit", "limit 5-godzinny", "5-Stunden-Limit", "límite de 5 horas", "limite de 5 heures", "limite de 5 horas", "5 小时限额", "5 時間の上限", "5시간 한도",
        "5-часовой лимит", "limite di 5 ore", "limiet van 5 uur", "5 saatlik limit", "5-годинний ліміт", "batas 5 jam", "giới hạn 5 giờ", "ขีดจำกัด 5 ชั่วโมง", "5 घंटे की सीमा", "5 小時限額", "5-timmarsgräns"]),
    ("kind.weekly", ["weekly limit", "limit tygodniowy", "Wochenlimit", "límite semanal", "limite hebdomadaire", "limite semanal", "每周限额", "週の上限", "주간 한도",
        "недельный лимит", "limite settimanale", "weeklimiet", "haftalık limit", "тижневий ліміт", "batas mingguan", "giới hạn tuần", "ขีดจำกัดรายสัปดาห์", "साप्ताहिक सीमा", "每週限額", "veckogräns"]),
    ("kind.monthly", ["monthly limit", "limit miesięczny", "Monatslimit", "límite mensual", "limite mensuelle", "limite mensal", "每月限额", "月の上限", "월간 한도",
        "месячный лимит", "limite mensile", "maandlimiet", "aylık limit", "місячний ліміт", "batas bulanan", "giới hạn tháng", "ขีดจำกัดรายเดือน", "मासिक सीमा", "每月限額", "månadsgräns"]),
    ("kind.daily", ["daily limit", "limit dzienny", "Tageslimit", "límite diario", "limite quotidienne", "limite diário", "每日限额", "1 日の上限", "일일 한도",
        "дневной лимит", "limite giornaliero", "daglimiet", "günlük limit", "денний ліміт", "batas harian", "giới hạn ngày", "ขีดจำกัดรายวัน", "दैनिक सीमा", "每日限額", "daggräns"]),
    ("kind.span", ["limit", "limit", "Limit", "límite", "limite", "limite", "限额", "上限", "한도",
        "лимит", "limite", "limiet", "limit", "ліміт", "batas", "giới hạn", "ขีดจำกัด", "सीमा", "限額", "gräns"]),
    ("notify.used", ["used", "zużyty w", "verbraucht:", "usado:", "utilisée :", "usado:", "已用", "使用済み", "사용",
        "использовано", "usato", "gebruikt:", "kullanıldı:", "використано", "terpakai", "đã dùng", "ใช้ไป", "उपयोग", "已用", "använd:"]),
    ("notify.left", ["{name}: {pct}% left", "{name}: zostało {pct}%", "{name}: noch {pct} % übrig", "{name}: queda un {pct} %", "{name} : il reste {pct} %", "{name}: restam {pct}%", "{name}：剩余 {pct}%", "{name}：残り {pct}%", "{name}: {pct}% 남음", "{name}: осталось {pct}%", "{name}: resta il {pct}%", "{name}: nog {pct}% over", "{name}: %{pct} kaldı", "{name}: залишилось {pct}%", "{name}: sisa {pct}%", "{name}: còn {pct}%", "{name}: เหลือ {pct}%", "{name}: {pct}% बाकी", "{name}：剩餘 {pct}%", "{name}: {pct} % kvar"]),
    ("notify.useIt", ["Use it before then.", "Wykorzystaj go wcześniej.", "Nutze es vorher.", "Aprovéchalo antes.", "Profitez-en avant.", "Aproveite antes disso.", "趁重置前用掉它。", "リセット前に使い切りましょう。", "초기화 전에 사용하세요.", "Используйте его до этого.", "Usalo prima di allora.", "Gebruik het voor die tijd.", "O zamana kadar kullanın.", "Використайте його до того.", "Gunakan sebelum itu.", "Hãy dùng trước lúc đó.", "ใช้ให้หมดก่อนเวลานั้น", "उससे पहले इसका इस्तेमाल करें।", "趁重置前用掉它。", "Använd den innan dess."]),
    ("notify.spike", ["Unusual day: {x}× your usual cost", "Nietypowy dzień: {x}× zwykłego kosztu", "Ungewöhnlicher Tag: {x}× die üblichen Kosten", "Día inusual: {x}× tu coste habitual", "Journée inhabituelle : {x}× votre coût habituel", "Dia incomum: {x}× o seu custo habitual", "异常的一天：通常费用的 {x} 倍", "いつもと違う日：通常の {x} 倍のコスト", "평소와 다른 날: 평소 비용의 {x}배", "Необычный день: в {x} раза дороже обычного", "Giornata insolita: {x}× il costo abituale", "Ongewone dag: {x}× je gebruikelijke kosten", "Olağandışı gün: normal maliyetin {x} katı", "Незвичний день: у {x} раза дорожче, ніж зазвичай", "Hari tidak biasa: {x}× biaya biasanya", "Ngày bất thường: gấp {x} lần chi phí thường ngày", "วันผิดปกติ: {x} เท่าของค่าใช้จ่ายปกติ", "असामान्य दिन: सामान्य लागत का {x}×", "異常的一天：平常費用的 {x} 倍", "Ovanlig dag: {x}× din vanliga kostnad"]),
    ("notify.spikeBody", ["Today {today}, usually about {usual} a day. An agent may be stuck in a loop.", "Dziś {today}, zwykle około {usual} dziennie. Może agent utknął w pętli.", "Heute {today}, sonst etwa {usual} pro Tag. Vielleicht hängt ein Agent in einer Schleife.", "Hoy {today}, normalmente unos {usual} al día. Puede que un agente esté atascado en un bucle.", "Aujourd’hui {today}, d’habitude environ {usual} par jour. Un agent tourne peut-être en boucle.", "Hoje {today}, normalmente cerca de {usual} por dia. Talvez um agente esteja preso em um loop.", "今天 {today}，平时每天约 {usual}。可能有代理陷入了循环。", "今日は {today}、普段は 1 日あたり約 {usual}。エージェントがループしているかもしれません。", "오늘 {today}, 평소에는 하루 약 {usual}. 에이전트가 루프에 빠졌을 수 있습니다.", "Сегодня {today}, обычно около {usual} в день. Возможно, агент застрял в цикле.", "Oggi {today}, di solito circa {usual} al giorno. Forse un agente è bloccato in un ciclo.", "Vandaag {today}, meestal ongeveer {usual} per dag. Misschien zit een agent vast in een lus.", "Bugün {today}, normalde günde yaklaşık {usual}. Bir ajan döngüde takılmış olabilir.", "Сьогодні {today}, зазвичай близько {usual} на день. Можливо, агент застряг у циклі.", "Hari ini {today}, biasanya sekitar {usual} sehari. Mungkin ada agen yang terjebak dalam loop.", "Hôm nay {today}, thường khoảng {usual} mỗi ngày. Có thể một agent đang bị kẹt trong vòng lặp.", "วันนี้ {today} ปกติประมาณ {usual} ต่อวัน อาจมีเอเจนต์ติดอยู่ในลูป", "आज {today}, आमतौर पर लगभग {usual} प्रतिदिन। हो सकता है कोई एजेंट लूप में फँसा हो।", "今天 {today}，平常每天約 {usual}。可能有代理陷入了迴圈。", "Idag {today}, vanligtvis cirka {usual} om dagen. Kanske har en agent fastnat i en loop."]),
    ("notify.week", ["Last week: {money}", "Zeszły tydzień: {money}", "Letzte Woche: {money}", "La semana pasada: {money}", "La semaine dernière : {money}", "Semana passada: {money}", "上周：{money}", "先週：{money}", "지난주: {money}", "Прошлая неделя: {money}", "La settimana scorsa: {money}", "Vorige week: {money}", "Geçen hafta: {money}", "Минулий тиждень: {money}", "Minggu lalu: {money}", "Tuần trước: {money}", "สัปดาห์ที่แล้ว: {money}", "पिछला सप्ताह: {money}", "上週：{money}", "Förra veckan: {money}"]),
    ("notify.weekVs", ["vs the week before", "w porównaniu z tygodniem wcześniej", "gegenüber der Woche davor", "respecto a la semana anterior", "par rapport à la semaine d’avant", "em relação à semana anterior", "相比再上一周", "前の週と比べて", "그 전 주 대비", "по сравнению с неделей до того", "rispetto alla settimana prima", "t.o.v. de week ervoor", "bir önceki haftaya göre", "порівняно з тижнем раніше", "dibanding minggu sebelumnya", "so với tuần trước đó", "เทียบกับสัปดาห์ก่อนหน้า", "उससे पहले के सप्ताह की तुलना में", "相較於再上一週", "jämfört med veckan innan"]),
    ("notify.renews", ["Renews", "Odnowi się", "Erneuert", "Se renueva", "Renouvelée", "Renova", "重置时间", "リセット", "초기화",
        "Обновится", "Si rinnova", "Wordt vernieuwd", "Yenilenir", "Оновиться", "Diperbarui", "Làm mới", "รีเซ็ต", "रीसेट", "重置時間", "Förnyas"]),
    ("notify.renewed", ["renewed", "odnowiony", "erneuert", "renovado", "renouvelée", "renovado", "已重置", "リセットされました", "초기화됨",
        "обновлён", "rinnovato", "vernieuwd", "yenilendi", "оновлено", "diperbarui", "đã làm mới", "รีเซ็ตแล้ว", "रीसेट हो गई", "已重置", "förnyad"]),
    ("notify.renewedBody", ["You are back to full speed.", "Możesz znowu pracować pełną parą.", "Du kannst wieder voll loslegen.", "Vuelves a ir a toda velocidad.", "Vous pouvez reprendre à plein régime.", "Você voltou à velocidade total.", "可以全速继续工作了。", "またフルスピードで使えます。", "다시 마음껏 사용할 수 있습니다.",
        "Можно снова работать в полную силу.", "Puoi tornare a pieno ritmo.", "Je kunt weer op volle snelheid.", "Tam hıza geri döndün.", "Можна знову працювати на повну.", "Anda kembali ke kecepatan penuh.", "Bạn đã có thể dùng hết tốc lực.", "ใช้งานได้เต็มที่อีกครั้ง", "अब आप फिर पूरी रफ़्तार से काम कर सकते हैं।", "可以全速繼續工作了。", "Du är tillbaka i full fart."]),
    ("notify.budget.day", ["Daily budget exceeded", "Przekroczony budżet dzienny", "Tagesbudget überschritten", "Presupuesto diario superado", "Budget quotidien dépassé", "Orçamento diário ultrapassado", "已超出每日预算", "1 日の予算を超えました", "일일 예산 초과",
        "Дневной бюджет превышен", "Budget giornaliero superato", "Dagbudget overschreden", "Günlük bütçe aşıldı", "Денний бюджет перевищено", "Anggaran harian terlampaui", "Vượt ngân sách ngày", "เกินงบรายวัน", "दैनिक बजट पार हो गया", "已超出每日預算", "Dagsbudgeten överskriden"]),
    ("notify.budget.month", ["Monthly budget exceeded", "Przekroczony budżet miesięczny", "Monatsbudget überschritten", "Presupuesto mensual superado", "Budget mensuel dépassé", "Orçamento mensal ultrapassado", "已超出每月预算", "月の予算を超えました", "월 예산 초과",
        "Месячный бюджет превышен", "Budget mensile superato", "Maandbudget overschreden", "Aylık bütçe aşıldı", "Місячний бюджет перевищено", "Anggaran bulanan terlampaui", "Vượt ngân sách tháng", "เกินงบรายเดือน", "मासिक बजट पार हो गया", "已超出每月預算", "Månadsbudgeten överskriden"]),
    ("notify.spent", ["Spent", "Wydane", "Ausgegeben", "Gastado", "Dépensé", "Gasto", "已花费", "使用額", "사용액",
        "Потрачено", "Speso", "Uitgegeven", "Harcanan", "Витрачено", "Terpakai", "Đã chi", "ใช้ไป", "खर्च", "已花費", "Spenderat"]),
    ("notify.budget", ["with a budget of", "przy budżecie", "bei einem Budget von", "con un presupuesto de", "pour un budget de", "com orçamento de", "预算为", "予算", "예산",
        "при бюджете", "con un budget di", "bij een budget van", "bütçe:", "при бюджеті", "dari anggaran", "trên ngân sách", "จากงบ", "बजट", "預算為", "av en budget på"]),
    ("dialog.savePng", ["Save image", "Zapisz obraz", "Bild speichern", "Guardar imagen", "Enregistrer l’image", "Salvar imagem", "保存图片", "画像を保存", "이미지 저장", "Сохранить изображение", "Salva immagine", "Afbeelding opslaan", "Görseli kaydet", "Зберегти зображення", "Simpan gambar", "Lưu ảnh", "บันทึกรูปภาพ", "छवि सहेजें", "儲存圖片", "Spara bild"]),
    ("dialog.saveCsv", ["Save CSV", "Zapisz CSV", "CSV speichern", "Guardar CSV", "Enregistrer le CSV", "Salvar CSV", "保存 CSV", "CSV を保存", "CSV 저장",
        "Сохранить CSV", "Salva CSV", "CSV opslaan", "CSV kaydet", "Зберегти CSV", "Simpan CSV", "Lưu CSV", "บันทึก CSV", "CSV सहेजें", "儲存 CSV", "Spara CSV"]),
    ("dialog.syncDir", ["Shared folder for usage", "Wspólny folder na użycie", "Gemeinsamer Ordner für die Nutzung", "Carpeta compartida para el uso", "Dossier partagé pour l'utilisation", "Pasta compartilhada para o uso", "用量共享文件夹", "使用量の共有フォルダー", "사용량 공유 폴더",
        "Общая папка для использования", "Cartella condivisa per l'utilizzo", "Gedeelde map voor gebruik", "Kullanım için ortak klasör", "Спільна тека для використання", "Folder bersama untuk penggunaan", "Thư mục dùng chung cho mức dùng", "โฟลเดอร์ที่ใช้ร่วมกันสำหรับการใช้งาน", "उपयोग के लिए साझा फ़ोल्डर", "用量共用資料夾", "Delad mapp för användning"]),
];

pub fn t(lang: &str, key: &str) -> &'static str {
    let col = LANGS.iter().position(|l| *l == lang).unwrap_or(0);
    ROWS.iter().find(|r| r.0 == key).map(|r| r.1[col]).unwrap_or("")
}

#[cfg(test)]
mod tests {
    #[test]
    fn every_language_has_every_string() {
        for (k, row) in super::ROWS {
            assert!(row.iter().all(|s| !s.is_empty()), "{k}");
        }
        assert_eq!(super::t("ja", "tray.quit"), "終了");
        assert_eq!(super::t("zh-TW", "tray.quit"), "結束");
        assert_eq!(super::t("xx", "tray.quit"), "Quit", "unknown language falls back to English");
    }
}
