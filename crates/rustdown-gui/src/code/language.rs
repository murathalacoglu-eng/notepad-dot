use std::path::Path;
pub(super) const LANGS: &[(&str, &str)] = &[
    ("Text", "txt log text"),
    ("Markdown", "md markdown mdx"),
    ("PHP", "php php3 php4 php5 php7 php8 phtml phps inc"),
    ("SQL", "sql mysql psql sqlite ddl"),
    ("JavaScript", "js cjs mjs jsx"),
    ("Google Apps Script", "gs"),
    ("TypeScript", "ts cts mts"),
    ("TSX", "tsx"),
    ("Python", "py pyw pyi"),
    ("HTML", "html htm xhtml shtml shtm"),
    ("CSS", "css"),
    ("XML", "xml svg xsl xslt xsd rss csproj config"),
    ("JSON", "json ipynb geojson"),
    ("JSONC", "jsonc"),
    ("Vue", "vue"),
    ("Svelte", "svelte"),
    ("SCSS", "scss sass"),
    ("Less", "less"),
    ("C", "c h"),
    ("C++", "cpp cc cxx hpp hxx hh"),
    ("C#", "cs csx"),
    ("Java", "java"),
    ("Kotlin", "kt kts"),
    ("Rust", "rs"),
    ("Go", "go"),
    ("Ruby", "rb rake"),
    ("Swift", "swift"),
    ("Dart", "dart"),
    ("Lua", "lua"),
    ("R", "r rmd"),
    ("Perl", "pl pm"),
    ("Scala", "scala sc"),
    ("Bash", "sh bash zsh fish bashrc zshrc"),
    ("PowerShell", "ps1 psm1 psd1"),
    ("Batch", "bat cmd"),
    ("YAML", "yaml yml"),
    ("TOML", "toml"),
    ("INI", "ini conf cfg properties"),
    ("dotenv", "env"),
    ("Registry", "reg"),
    ("Dockerfile", "dockerfile containerfile"),
    ("Makefile", "makefile gnumakefile mk"),
    ("Nginx", "nginx"),
    ("Apache", "htaccess"),
    ("GraphQL", "gql graphql"),
    ("Diff", "patch diff"),
    ("CMake", "cmake"),
    ("Clojure", "clj cljs"),
    ("Elixir", "ex exs"),
    ("Haskell", "hs"),
    ("Julia", "jl"),
    ("Visual Basic", "vb vbs"),
    ("Pascal", "pas pp"),
    ("Groovy", "groovy gradle"),
    ("LaTeX", "tex"),
    ("Zig", "zig"),
    ("Kubernetes", "k8s"),
];
pub(super) fn key(path: &Path) -> String {
    let name = path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or_default()
        .to_lowercase();
    match name.as_str() {
        "nginx.conf" => "nginx".into(),
        "httpd.conf" | "apache2.conf" => "htaccess".into(),
        "cmakelists.txt" => "cmake".into(),
        _ if name.starts_with(".env.") => "env".into(),
        _ if name.starts_with("dockerfile.") => "dockerfile".into(),
        _ => name.rsplit('.').next().unwrap_or_default().to_owned(),
    }
}
// Only direct service calls are known here. Methods on returned objects
// depend on their type and use the normal completion path.
pub(super) const APPS_SERVICES: &[(&str, &str)] = &[
    (
        "SpreadsheetApp",
        "getActiveSpreadsheet getActiveSheet getActive getActiveRange getUi openById openByUrl create flush",
    ),
    (
        "GmailApp",
        "sendEmail search getInboxThreads getThreadById getMessageById createDraft getUserLabels",
    ),
    (
        "DriveApp",
        "getFileById getFolderById getFiles getFolders createFile createFolder getRootFolder searchFiles",
    ),
    (
        "DocumentApp",
        "getActiveDocument getUi openById openByUrl create",
    ),
    (
        "CalendarApp",
        "getDefaultCalendar getCalendarById getCalendarsByName getEvents createEvent",
    ),
    ("FormApp", "getActiveForm getUi openById openByUrl create"),
    (
        "SlidesApp",
        "getActivePresentation getUi openById openByUrl create",
    ),
    ("MailApp", "sendEmail getRemainingDailyQuota"),
    (
        "ScriptApp",
        "newTrigger getProjectTriggers deleteTrigger getScriptId getService",
    ),
    (
        "HtmlService",
        "createHtmlOutput createHtmlOutputFromFile createTemplate createTemplateFromFile",
    ),
    ("ContentService", "createTextOutput"),
    ("UrlFetchApp", "fetch fetchAll getRequest"),
    (
        "PropertiesService",
        "getScriptProperties getUserProperties getDocumentProperties",
    ),
    (
        "CacheService",
        "getScriptCache getUserCache getDocumentCache",
    ),
    ("LockService", "getScriptLock getUserLock getDocumentLock"),
    (
        "Utilities",
        "formatDate parseDate getUuid newBlob sleep base64Encode base64Decode parseCsv",
    ),
    ("Logger", "log getLog clear"),
    (
        "Session",
        "getActiveUser getEffectiveUser getScriptTimeZone getActiveUserLocale",
    ),
    ("LanguageApp", "translate"),
    (
        "XmlService",
        "parse createDocument createElement getPrettyFormat",
    ),
];

pub(super) fn apps_script_paste(text: &str) -> bool {
    let head = text[..text.floor_char_boundary(text.len().min(4096))]
        .trim_start_matches('\u{feff}')
        .trim_start();
    if head.contains("```") || head.contains("~~~") {
        return false;
    }
    let Some(first) = head
        .lines()
        .map(str::trim_start)
        .find(|line| !line.is_empty() && !line.starts_with(['/', '*']))
    else {
        return false;
    };
    if !matches!(
        first.split_ascii_whitespace().next(),
        Some("function" | "async" | "const" | "let" | "var" | "return")
    ) && !APPS_SERVICES
        .iter()
        .any(|(svc, _)| first.strip_prefix(svc).is_some_and(|s| s.starts_with('.')))
    {
        return false;
    }
    // Require a direct method call, not just a service name in prose.
    head.lines().any(|line| {
        let line = line.trim_start();
        let expr = if line.starts_with("function ") {
            line.split_once('{')
                .map_or("", |(_, body)| body.trim_start())
        } else {
            line
        };
        let expr =
            if expr.starts_with("const ") || expr.starts_with("var ") || expr.starts_with("let ") {
                expr.split_once('=').map_or("", |(_, rhs)| rhs.trim_start())
            } else {
                expr.strip_prefix("return ").unwrap_or(expr)
            };
        let Some((receiver, call)) = expr.split_once('.') else {
            return false;
        };
        let Some((method, _)) = call.split_once('(') else {
            return false;
        };
        APPS_SERVICES.iter().any(|(name, methods)| {
            *name == receiver
                && methods
                    .split_ascii_whitespace()
                    .any(|m| m == method.trim_end())
        })
    })
}

pub(super) fn by_key(key: &str) -> Option<&'static str> {
    LANGS
        .iter()
        .find(|(_, ext)| ext.split_ascii_whitespace().any(|x| x == key))
        .map(|&(name, _)| name)
}

pub(super) fn html_document(text: &str) -> bool {
    let head = text[..text.floor_char_boundary(text.len().min(512))]
        .trim_start_matches('\u{feff}')
        .trim_start();
    head.get(..14)
        .is_some_and(|s| s.eq_ignore_ascii_case("<!doctype html"))
        || (head
            .get(..5)
            .is_some_and(|s| s.eq_ignore_ascii_case("<html"))
            && head[5..].starts_with(|c: char| c == '>' || c.is_ascii_whitespace()))
}

pub(super) fn detect(key: &str, text: &str) -> &'static str {
    if let Some(lang) = by_key(key) {
        return lang;
    }
    let head = text[..text.floor_char_boundary(text.len().min(512))]
        .trim_start_matches('\u{feff}')
        .trim_start();
    if head.starts_with("#!") {
        let line = head.lines().next().unwrap_or_default();
        for (cmd, l) in [
            ("python", "Python"),
            ("node", "JavaScript"),
            ("ruby", "Ruby"),
            ("php", "PHP"),
            ("perl", "Perl"),
            ("pwsh", "PowerShell"),
            ("sh", "Bash"),
        ] {
            if line.contains(cmd) {
                return l;
            }
        }
    }
    if head.starts_with("<?php") {
        "PHP"
    } else if key.is_empty() && apps_script_paste(text) {
        "Google Apps Script"
    } else if head.starts_with("<?xml") {
        "XML"
    } else if html_document(head) {
        "HTML"
    } else {
        "Text"
    }
}
pub(super) fn grammar(lang: &str) -> Option<tree_sitter::Language> {
    Some(
        match lang {
            "PHP" => tree_sitter_php::LANGUAGE_PHP,
            "SQL" => tree_sitter_sequel::LANGUAGE,
            "Python" => tree_sitter_python::LANGUAGE,
            "JavaScript" | "Google Apps Script" => tree_sitter_javascript::LANGUAGE,
            "TypeScript" => tree_sitter_typescript::LANGUAGE_TYPESCRIPT,
            "TSX" => tree_sitter_typescript::LANGUAGE_TSX,
            "HTML" => tree_sitter_html::LANGUAGE,
            "CSS" => tree_sitter_css::LANGUAGE,
            "XML" => tree_sitter_xml::LANGUAGE_XML,
            "JSON" => tree_sitter_json::LANGUAGE,
            "Rust" => tree_sitter_rust::LANGUAGE,
            "C" => tree_sitter_c::LANGUAGE,
            "C++" => tree_sitter_cpp::LANGUAGE,
            "C#" => tree_sitter_c_sharp::LANGUAGE,
            "Java" => tree_sitter_java::LANGUAGE,
            "Go" => tree_sitter_go::LANGUAGE,
            _ => return None,
        }
        .into(),
    )
}
pub(super) fn words(lang: &str) -> &'static str {
    match lang {
        "SQL" => {
            "SELECT FROM WHERE JOIN LEFT RIGHT INNER OUTER ON AS AND OR NOT IN IS NULL LIKE ORDER BY GROUP HAVING LIMIT OFFSET INSERT INTO VALUES UPDATE SET DELETE ALTER CREATE DROP TABLE INDEX VIEW DATABASE UNION DISTINCT COUNT SUM AVG MAX MIN WITH CASE WHEN THEN ELSE END PRIMARY KEY REFERENCES DEFAULT VARCHAR INTEGER INT TEXT DATE DESC ASC BETWEEN EXISTS BEGIN COMMIT ROLLBACK PROCEDURE FUNCTION TRIGGER RETURNING OVER PARTITION UNIQUE CONSTRAINT"
        }
        "PHP" => {
            "echo print array isset unset include require require_once include_once foreach as public protected private static function class namespace use trait interface extends implements abstract final global new return if else elseif endif try catch throw finally switch case break continue for while do match null true false string int bool void yield fn readonly const parent self"
        }
        "Python" => {
            "def async await class if elif else import from as not or and is in for while with try except finally raise return break continue pass yield None True False lambda assert global nonlocal del match case print len range str list int dict enumerate"
        }
        "CSS" | "SCSS" | "Less" => {
            "color display grid flex margin padding border background font position width height relative absolute block inline none red blue green white black transparent auto important inherit var calc media keyframes"
        }
        "HTML" | "XML" | "Vue" | "Svelte" => {
            "html head body title div span main header footer section article button nav label table tbody tr td form input select option img a link meta style script class id href src type name value alt"
        }
        "Bash" | "PowerShell" | "Batch" => {
            "if then else fi done do while for in case esac function return exit export echo set local source param foreach end switch break continue try catch call goto rem"
        }
        "Rust" => {
            "fn pub self Self mut struct enum impl trait let use mod if else match while loop for in const static type true false return break continue async await dyn move ref unsafe where as crate super Box String Result Option Some None Ok Err"
        }
        "Ruby" | "Lua" | "Elixir" => {
            "def end module class if elsif else elseif do then and or not for while require local return self function nil true false until in unless begin rescue"
        }
        "Dockerfile" => {
            "FROM RUN COPY ADD WORKDIR ENTRYPOINT CMD ENV ARG EXPOSE USER LABEL VOLUME SHELL HEALTHCHECK"
        }
        "TOML" | "YAML" | "JSON" | "JSONC" | "INI" | "dotenv" => "true false null yes no on off",
        _ => {
            "abstract async await boolean bool break case catch char class const continue default delete do double enum export extends false finally float for foreach from func function get if else implements import in instanceof int interface let long namespace new null object of package private protected public readonly return set short static string struct super switch this throw throws true try type typeof undefined using var void while yield override virtual final signed unsigned sizeof typedef auto template include define println print val fun as is out ref record required dynamic"
        }
    }
}
pub(super) fn keyword(lang: &str, w: &str) -> bool {
    w.len() <= 24
        && words(lang).split_ascii_whitespace().any(|k| {
            if matches!(lang, "SQL" | "Batch" | "PowerShell" | "Dockerfile") {
                k.eq_ignore_ascii_case(w)
            } else {
                k == w
            }
        })
}
