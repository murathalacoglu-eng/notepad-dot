pub(crate) fn launcher_title() -> &'static str {
    winrust_common::t!("Поиск Notepad.", "Notepad. Search", ar: "بحث Notepad.", zh: "Notepad. 搜索", tw: "Notepad. 搜尋", ja: "Notepad. 検索", pt: "Pesquisa Notepad.", cs: "Vyhledávání Notepad.", es: "Búsqueda de Notepad.", de: "Notepad.-Suche", fr: "Recherche Notepad.", tr: "Notepad. Arama", ko: "Notepad. 검색", uk: "Пошук Notepad.")
}

/// "3 файла", "3 files", "3 ファイル", "3 arquivos", "3 个文件": Russian needs three forms, the others one.
pub(crate) fn count_text(
    n: usize,
    ru: (&str, &str, &str),
    en: &str,
    ja: &str,
    pt: &str,
    zh: &str,
) -> String {
    match winrust_common::lang!() {
        winrust_common::Lang::Ru => format!(
            "{n} {}",
            match (n % 10, n % 100) {
                (1, x) if x != 11 => ru.0,
                (2..=4, x) if !(12..=14).contains(&x) => ru.1,
                _ => ru.2,
            }
        ),
        winrust_common::Lang::Uk => {
            let forms = match en {
                "file" => ("файл", "файли", "файлів"),
                "item" => ("елемент", "елементи", "елементів"),
                "registry entry" => ("запис", "записи", "записів"),
                _ => ("результат", "результати", "результатів"),
            };
            format!(
                "{n} {}",
                match (n % 10, n % 100) {
                    (1, x) if x != 11 => forms.0,
                    (2..=4, x) if !(12..=14).contains(&x) => forms.1,
                    _ => forms.2,
                }
            )
        }
        winrust_common::Lang::Es => format!(
            "{n} {}",
            match (en, n == 1) {
                ("file", true) => "archivo",
                ("file", false) => "archivos",
                ("item", true) => "elemento",
                ("item", false) => "elementos",
                ("registry entry", true) => "entrada del registro",
                ("registry entry", false) => "entradas del registro",
                (_, true) => "resultado",
                _ => "resultados",
            }
        ),
        winrust_common::Lang::De => format!(
            "{n} {}",
            match (en, n == 1) {
                ("file", true) => "Datei",
                ("file", false) => "Dateien",
                ("item", true) => "Element",
                ("item", false) => "Elemente",
                ("registry entry", true) => "Registrierungseintrag",
                ("registry entry", false) => "Registrierungseinträge",
                (_, true) => "Ergebnis",
                _ => "Ergebnisse",
            }
        ),
        winrust_common::Lang::Fr => format!(
            "{n} {}",
            match (en, n == 1) {
                ("file", true) => "fichier",
                ("file", false) => "fichiers",
                ("item", true) => "élément",
                ("item", false) => "éléments",
                ("registry entry", true) => "entrée du registre",
                ("registry entry", false) => "entrées du registre",
                (_, true) => "résultat",
                _ => "résultats",
            }
        ),
        winrust_common::Lang::Tr => format!(
            "{n} {}",
            match (en, n == 1) {
                ("file", true) => "dosya",
                ("file", false) => "dosya",
                ("item", true) => "öğe",
                ("item", false) => "öğe",
                ("registry entry", true) => "kayıt defteri girdisi",
                ("registry entry", false) => "kayıt defteri girdisi",
                (_, true) => "sonuç",
                _ => "sonuç",
            }
        ),
        winrust_common::Lang::ZhTw => format!(
            "{n} {}",
            match (en, n == 1) {
                ("file", true) => "個檔案",
                ("file", false) => "個檔案",
                ("item", true) => "個項目",
                ("item", false) => "個項目",
                ("registry entry", true) => "個登錄檔項目",
                ("registry entry", false) => "個登錄檔項目",
                (_, true) => "筆結果",
                _ => "筆結果",
            }
        ),
        winrust_common::Lang::Ko => format!(
            "{n}{}",
            match en {
                "file" => "개 파일",
                "item" => "개 항목",
                "registry entry" => "개 레지스트리 항목",
                _ => "개 결과",
            }
        ),
        winrust_common::Lang::Ja => format!("{n} {ja}"),
        winrust_common::Lang::Pt => format!("{n} {pt}"),
        winrust_common::Lang::Zh => format!("{n} {zh}"),
        winrust_common::Lang::Ar => {
            let forms = match en {
                "file" => ("ملف", "ملفان", "ملفات", "ملفًا"),
                "item" => ("عنصر", "عنصران", "عناصر", "عنصرًا"),
                "registry entry" => (
                    "إدخال في السجل",
                    "إدخالان في السجل",
                    "إدخالات في السجل",
                    "إدخالًا في السجل",
                ),
                _ => ("نتيجة", "نتيجتان", "نتائج", "نتيجةً"),
            };
            format!(
                "{n} {}",
                match (n, n % 100) {
                    (1, _) => forms.0,
                    (2, _) => forms.1,
                    (_, 3..=10) => forms.2,
                    (_, 11..=99) => forms.3,
                    _ => forms.0,
                }
            )
        }
        winrust_common::Lang::En | winrust_common::Lang::Cs => {
            format!("{n} {en}{}", if n == 1 { "" } else { "s" })
        }
    }
}

pub(crate) fn items_text(n: usize) -> String {
    count_text(
        n,
        ("элемент", "элемента", "элементов"),
        "item",
        "項目",
        "item",
        "个项目",
    )
}

pub(crate) fn results_text(n: usize) -> String {
    count_text(
        n,
        ("результат", "результата", "результатов"),
        "result",
        "件",
        "resultado",
        "个结果",
    )
}
