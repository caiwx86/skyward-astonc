//! The words of the file page, in every language the recovery's own
//! screens speak. The page needs nothing from the internet, so its
//! dictionary travels with the image and is chosen from what the browser
//! says it reads, or from the language menu on the page itself.

/// The words the page and its script use. Every language gives all of
/// them; a missing one is a compile error.
#[derive(Debug, Clone, Copy)]
pub struct Texts {
    pub title: &'static str,
    pub files: &'static str,
    pub left_suffix: &'static str,
    pub read_only: &'static str,
    pub read_write: &'static str,
    pub upload: &'static str,
    pub new_folder: &'static str,
    pub pin: &'static str,
    pub rename: &'static str,
    pub delete: &'static str,
    pub rename_prompt: &'static str,
    pub delete_prompt: &'static str,
    pub folder_prompt: &'static str,
    pub empty: &'static str,
    pub loading: &'static str,
    pub folder_error: &'static str,
    pub url_title: &'static str,
    pub url_hint: &'static str,
    pub url_placeholder: &'static str,
    pub download: &'static str,
    pub logs: &'static str,
    pub language: &'static str,
    pub paste_url: &'static str,
    pub downloading: &'static str,
    pub done: &'static str,
    pub failed: &'static str,
    pub uploaded: &'static str,
    pub login: &'static str,
}

macro_rules! catalog {
    ($name:ident, $($key:ident: $value:expr),* $(,)?) => {
        const $name: Texts = Texts { $($key: $value),* };
    };
}

catalog!(EN,
    title: "Skyward files",
    files: "files",
    left_suffix: "s left",
    read_only: "read only",
    read_write: "read and write",
    upload: "Upload",
    new_folder: "New folder",
    pin: "PIN for changes",
    rename: "Rename",
    delete: "Delete",
    rename_prompt: "New name",
    delete_prompt: "Delete {name}?",
    folder_prompt: "Folder name",
    empty: "This folder is empty",
    loading: "Loading…",
    folder_error: "Could not read the folder: ",
    url_title: "Download a package from a URL",
    url_hint: "A long https address can be pasted here from another phone or computer; the recovery downloads the zip into Download/ and shows its SHA256 on the screen.",
    url_placeholder: "https://example.com/ota/update.zip",
    download: "Download",
    logs: "Download the exported logs (tar)",
    language: "Language",
    paste_url: "Paste an https address first",
    downloading: "The recovery is downloading it",
    done: "Done",
    failed: "Failed: ",
    uploaded: "uploaded",
    login: "Log in with the account and password the phone's Network tools page shows.",
);

catalog!(ZH_HANS,
    title: "Skyward 文件",
    files: "文件",
    left_suffix: "秒剩余",
    read_only: "只读",
    read_write: "可读写",
    upload: "上传",
    new_folder: "新建文件夹",
    pin: "修改需要 PIN",
    rename: "重命名",
    delete: "删除",
    rename_prompt: "新名称",
    delete_prompt: "删除 {name}？",
    folder_prompt: "文件夹名称",
    empty: "此文件夹为空",
    loading: "加载中…",
    folder_error: "无法读取文件夹：",
    url_title: "从 URL 下载刷机包",
    url_hint: "可在另一台手机或电脑上粘贴很长的 https 地址；recovery 会把 zip 下载到 Download/，并在屏幕显示其 SHA256。",
    url_placeholder: "https://example.com/ota/update.zip",
    download: "下载",
    logs: "下载已导出的日志（tar）",
    language: "语言",
    paste_url: "请先粘贴 https 地址",
    downloading: "recovery 正在下载",
    done: "完成",
    failed: "失败：",
    uploaded: "已上传",
    login: "请使用手机「网络工具」页面显示的账号和密码登录。",
);

catalog!(ZH_HANT,
    title: "Skyward 檔案",
    files: "檔案",
    left_suffix: "秒剩餘",
    read_only: "唯讀",
    read_write: "可讀寫",
    upload: "上傳",
    new_folder: "新增資料夾",
    pin: "修改需要 PIN",
    rename: "重新命名",
    delete: "刪除",
    rename_prompt: "新名稱",
    delete_prompt: "刪除 {name}？",
    folder_prompt: "資料夾名稱",
    empty: "此資料夾為空",
    loading: "載入中…",
    folder_error: "無法讀取資料夾：",
    url_title: "從 URL 下載刷機包",
    url_hint: "可在另一台手機或電腦上貼上很長的 https 網址；recovery 會把 zip 下載到 Download/，並在螢幕顯示其 SHA256。",
    url_placeholder: "https://example.com/ota/update.zip",
    download: "下載",
    logs: "下載已匯出的日誌（tar）",
    language: "語言",
    paste_url: "請先貼上 https 網址",
    downloading: "recovery 正在下載",
    done: "完成",
    failed: "失敗：",
    uploaded: "已上傳",
    login: "請使用手機「網路工具」頁面顯示的帳號與密碼登入。",
);

catalog!(DE,
    title: "Skyward Dateien",
    files: "Dateien",
    left_suffix: "s übrig",
    read_only: "Nur lesen",
    read_write: "Lesen und schreiben",
    upload: "Hochladen",
    new_folder: "Neuer Ordner",
    pin: "PIN für Änderungen",
    rename: "Umbenennen",
    delete: "Löschen",
    rename_prompt: "Neuer Name",
    delete_prompt: "{name} löschen?",
    folder_prompt: "Ordnername",
    empty: "Dieser Ordner ist leer",
    loading: "Wird geladen…",
    folder_error: "Ordner konnte nicht gelesen werden: ",
    url_title: "Paket von einer URL herunterladen",
    url_hint: "Eine lange https-Adresse kann hier von einem anderen Telefon oder Computer eingefügt werden; die Recovery lädt die zip nach Download/ und zeigt ihren SHA256 auf dem Bildschirm.",
    url_placeholder: "https://example.com/ota/update.zip",
    download: "Herunterladen",
    logs: "Exportierte Protokolle herunterladen (tar)",
    language: "Sprache",
    paste_url: "Zuerst eine https-Adresse einfügen",
    downloading: "Die Recovery lädt sie herunter",
    done: "Fertig",
    failed: "Fehlgeschlagen: ",
    uploaded: "hochgeladen",
    login: "Mit dem Benutzernamen und Passwort anmelden, die die Seite „Netzwerkwerkzeuge“ des Telefons zeigt.",
);

catalog!(ES,
    title: "Archivos de Skyward",
    files: "archivos",
    left_suffix: "s restantes",
    read_only: "solo lectura",
    read_write: "lectura y escritura",
    upload: "Subir",
    new_folder: "Nueva carpeta",
    pin: "PIN para cambios",
    rename: "Renombrar",
    delete: "Eliminar",
    rename_prompt: "Nuevo nombre",
    delete_prompt: "¿Eliminar {name}?",
    folder_prompt: "Nombre de la carpeta",
    empty: "Esta carpeta está vacía",
    loading: "Cargando…",
    folder_error: "No se pudo leer la carpeta: ",
    url_title: "Descargar un paquete desde una URL",
    url_hint: "Una dirección https larga se puede pegar aquí desde otro teléfono u ordenador; la recovery descarga el zip en Download/ y muestra su SHA256 en la pantalla.",
    url_placeholder: "https://example.com/ota/update.zip",
    download: "Descargar",
    logs: "Descargar los registros exportados (tar)",
    language: "Idioma",
    paste_url: "Pega primero una dirección https",
    downloading: "La recovery la está descargando",
    done: "Hecho",
    failed: "Error: ",
    uploaded: "subido",
    login: "Inicia sesión con la cuenta y la contraseña que muestra la página «Herramientas de red» del teléfono.",
);

catalog!(FR,
    title: "Fichiers Skyward",
    files: "fichiers",
    left_suffix: "s restantes",
    read_only: "lecture seule",
    read_write: "lecture et écriture",
    upload: "Envoyer",
    new_folder: "Nouveau dossier",
    pin: "PIN pour les modifications",
    rename: "Renommer",
    delete: "Supprimer",
    rename_prompt: "Nouveau nom",
    delete_prompt: "Supprimer {name} ?",
    folder_prompt: "Nom du dossier",
    empty: "Ce dossier est vide",
    loading: "Chargement…",
    folder_error: "Impossible de lire le dossier : ",
    url_title: "Télécharger un paquet depuis une URL",
    url_hint: "Une longue adresse https peut être collée ici depuis un autre téléphone ou ordinateur ; le recovery télécharge le zip dans Download/ et affiche son SHA256 à l'écran.",
    url_placeholder: "https://example.com/ota/update.zip",
    download: "Télécharger",
    logs: "Télécharger les journaux exportés (tar)",
    language: "Langue",
    paste_url: "Collez d'abord une adresse https",
    downloading: "Le recovery le télécharge",
    done: "Terminé",
    failed: "Échec : ",
    uploaded: "envoyé",
    login: "Connectez-vous avec le compte et le mot de passe indiqués sur la page « Outils réseau » du téléphone.",
);

catalog!(ID,
    title: "Berkas Skyward",
    files: "berkas",
    left_suffix: "detik tersisa",
    read_only: "hanya baca",
    read_write: "baca dan tulis",
    upload: "Unggah",
    new_folder: "Folder baru",
    pin: "PIN untuk perubahan",
    rename: "Ganti nama",
    delete: "Hapus",
    rename_prompt: "Nama baru",
    delete_prompt: "Hapus {name}?",
    folder_prompt: "Nama folder",
    empty: "Folder ini kosong",
    loading: "Memuat…",
    folder_error: "Folder tidak dapat dibaca: ",
    url_title: "Unduh paket dari URL",
    url_hint: "Alamat https yang panjang dapat ditempel di sini dari ponsel atau komputer lain; recovery mengunduh zip ke Download/ dan menampilkan SHA256-nya di layar.",
    url_placeholder: "https://example.com/ota/update.zip",
    download: "Unduh",
    logs: "Unduh log yang diekspor (tar)",
    language: "Bahasa",
    paste_url: "Tempel alamat https terlebih dahulu",
    downloading: "Recovery sedang mengunduh",
    done: "Selesai",
    failed: "Gagal: ",
    uploaded: "terunggah",
    login: "Masuk dengan akun dan kata sandi yang ditampilkan pada halaman «Alat jaringan» ponsel.",
);

catalog!(IT,
    title: "File di Skyward",
    files: "file",
    left_suffix: "s rimanenti",
    read_only: "sola lettura",
    read_write: "lettura e scrittura",
    upload: "Carica",
    new_folder: "Nuova cartella",
    pin: "PIN per le modifiche",
    rename: "Rinomina",
    delete: "Elimina",
    rename_prompt: "Nuovo nome",
    delete_prompt: "Eliminare {name}?",
    folder_prompt: "Nome della cartella",
    empty: "Questa cartella è vuota",
    loading: "Caricamento…",
    folder_error: "Impossibile leggere la cartella: ",
    url_title: "Scarica un pacchetto da un URL",
    url_hint: "Un indirizzo https lungo può essere incollato qui da un altro telefono o computer; la recovery scarica lo zip in Download/ e mostra il suo SHA256 sullo schermo.",
    url_placeholder: "https://example.com/ota/update.zip",
    download: "Scarica",
    logs: "Scarica i log esportati (tar)",
    language: "Lingua",
    paste_url: "Incolla prima un indirizzo https",
    downloading: "La recovery lo sta scaricando",
    done: "Fatto",
    failed: "Errore: ",
    uploaded: "caricato",
    login: "Accedi con l'account e la password mostrati nella pagina «Strumenti di rete» del telefono.",
);

catalog!(JA,
    title: "Skyward ファイル",
    files: "ファイル",
    left_suffix: "秒残り",
    read_only: "読み取り専用",
    read_write: "読み書き可能",
    upload: "アップロード",
    new_folder: "新しいフォルダ",
    pin: "変更には PIN",
    rename: "名前を変更",
    delete: "削除",
    rename_prompt: "新しい名前",
    delete_prompt: "{name} を削除しますか？",
    folder_prompt: "フォルダ名",
    empty: "このフォルダは空です",
    loading: "読み込み中…",
    folder_error: "フォルダを読み込めません: ",
    url_title: "URL からパッケージをダウンロード",
    url_hint: "長い https アドレスは別のスマートフォンやパソコンからここに貼り付けられます。recovery が zip を Download/ に保存し、SHA256 を画面に表示します。",
    url_placeholder: "https://example.com/ota/update.zip",
    download: "ダウンロード",
    logs: "書き出したログをダウンロード (tar)",
    language: "言語",
    paste_url: "先に https アドレスを貼り付けてください",
    downloading: "recovery がダウンロード中",
    done: "完了",
    failed: "失敗: ",
    uploaded: "アップロード済み",
    login: "スマートフォンの「ネットワークツール」画面に表示されたアカウントとパスワードでログインしてください。",
);

catalog!(PL,
    title: "Pliki Skyward",
    files: "pliki",
    left_suffix: "s pozostało",
    read_only: "tylko odczyt",
    read_write: "odczyt i zapis",
    upload: "Wyślij",
    new_folder: "Nowy folder",
    pin: "PIN do zmian",
    rename: "Zmień nazwę",
    delete: "Usuń",
    rename_prompt: "Nowa nazwa",
    delete_prompt: "Usunąć {name}?",
    folder_prompt: "Nazwa folderu",
    empty: "Ten folder jest pusty",
    loading: "Wczytywanie…",
    folder_error: "Nie można odczytać folderu: ",
    url_title: "Pobierz paczkę z adresu URL",
    url_hint: "Długi adres https można wkleić tutaj z innego telefonu lub komputera; recovery pobierze zip do Download/ i pokaże jego SHA256 na ekranie.",
    url_placeholder: "https://example.com/ota/update.zip",
    download: "Pobierz",
    logs: "Pobierz wyeksportowane logi (tar)",
    language: "Język",
    paste_url: "Najpierw wklej adres https",
    downloading: "Recovery pobiera plik",
    done: "Gotowe",
    failed: "Błąd: ",
    uploaded: "wysłano",
    login: "Zaloguj się kontem i hasłem pokazanym na stronie „Narzędzia sieciowe” telefonu.",
);

catalog!(PT_BR,
    title: "Arquivos do Skyward",
    files: "arquivos",
    left_suffix: "s restantes",
    read_only: "somente leitura",
    read_write: "leitura e escrita",
    upload: "Enviar",
    new_folder: "Nova pasta",
    pin: "PIN para alterações",
    rename: "Renomear",
    delete: "Excluir",
    rename_prompt: "Novo nome",
    delete_prompt: "Excluir {name}?",
    folder_prompt: "Nome da pasta",
    empty: "Esta pasta está vazia",
    loading: "Carregando…",
    folder_error: "Não foi possível ler a pasta: ",
    url_title: "Baixar um pacote de uma URL",
    url_hint: "Um endereço https longo pode ser colado aqui de outro celular ou computador; o recovery baixa o zip em Download/ e mostra seu SHA256 na tela.",
    url_placeholder: "https://example.com/ota/update.zip",
    download: "Baixar",
    logs: "Baixar os registros exportados (tar)",
    language: "Idioma",
    paste_url: "Cole um endereço https primeiro",
    downloading: "O recovery está baixando",
    done: "Concluído",
    failed: "Falha: ",
    uploaded: "enviado",
    login: "Entre com a conta e a senha mostradas na página «Ferramentas de rede» do celular.",
);

catalog!(RU,
    title: "Файлы Skyward",
    files: "файлы",
    left_suffix: "с осталось",
    read_only: "только чтение",
    read_write: "чтение и запись",
    upload: "Загрузить",
    new_folder: "Новая папка",
    pin: "PIN для изменений",
    rename: "Переименовать",
    delete: "Удалить",
    rename_prompt: "Новое имя",
    delete_prompt: "Удалить {name}?",
    folder_prompt: "Имя папки",
    empty: "Папка пуста",
    loading: "Загрузка…",
    folder_error: "Не удалось прочитать папку: ",
    url_title: "Скачать пакет по URL",
    url_hint: "Длинный https-адрес можно вставить сюда с другого телефона или компьютера; recovery скачает zip в Download/ и покажет его SHA256 на экране.",
    url_placeholder: "https://example.com/ota/update.zip",
    download: "Скачать",
    logs: "Скачать экспортированные журналы (tar)",
    language: "Язык",
    paste_url: "Сначала вставьте https-адрес",
    downloading: "Recovery скачивает",
    done: "Готово",
    failed: "Ошибка: ",
    uploaded: "загружено",
    login: "Войдите с учётной записью и паролем, показанными на странице «Сетевые инструменты» телефона.",
);

catalog!(TR,
    title: "Skyward dosyaları",
    files: "dosyalar",
    left_suffix: "sn kaldı",
    read_only: "salt okunur",
    read_write: "okuma ve yazma",
    upload: "Yükle",
    new_folder: "Yeni klasör",
    pin: "Değişiklikler için PIN",
    rename: "Yeniden adlandır",
    delete: "Sil",
    rename_prompt: "Yeni ad",
    delete_prompt: "{name} silinsin mi?",
    folder_prompt: "Klasör adı",
    empty: "Bu klasör boş",
    loading: "Yükleniyor…",
    folder_error: "Klasör okunamadı: ",
    url_title: "URL'den paket indir",
    url_hint: "Uzun bir https adresi başka bir telefondan veya bilgisayardan buraya yapıştırılabilir; recovery zip'i Download/ klasörüne indirir ve SHA256 değerini ekranda gösterir.",
    url_placeholder: "https://example.com/ota/update.zip",
    download: "İndir",
    logs: "Dışa aktarılan günlükleri indir (tar)",
    language: "Dil",
    paste_url: "Önce bir https adresi yapıştırın",
    downloading: "Recovery indiriyor",
    done: "Tamam",
    failed: "Başarısız: ",
    uploaded: "yüklendi",
    login: "Telefonun «Ağ araçları» sayfasında gösterilen hesap ve parola ile giriş yapın.",
);

catalog!(UK,
    title: "Файли Skyward",
    files: "файли",
    left_suffix: "с залишилося",
    read_only: "лише читання",
    read_write: "читання і запис",
    upload: "Надіслати",
    new_folder: "Нова папка",
    pin: "PIN для змін",
    rename: "Перейменувати",
    delete: "Видалити",
    rename_prompt: "Нова назва",
    delete_prompt: "Видалити {name}?",
    folder_prompt: "Назва папки",
    empty: "Ця папка порожня",
    loading: "Завантаження…",
    folder_error: "Не вдалося прочитати папку: ",
    url_title: "Завантажити пакет за URL",
    url_hint: "Довгу https-адресу можна вставити сюди з іншого телефона чи комп'ютера; recovery завантажить zip до Download/ і покаже його SHA256 на екрані.",
    url_placeholder: "https://example.com/ota/update.zip",
    download: "Завантажити",
    logs: "Завантажити експортовані журнали (tar)",
    language: "Мова",
    paste_url: "Спочатку вставте https-адресу",
    downloading: "Recovery завантажує",
    done: "Готово",
    failed: "Помилка: ",
    uploaded: "надіслано",
    login: "Увійдіть з обліковим записом і паролем, показаними на сторінці «Мережеві інструменти» телефона.",
);

catalog!(VI,
    title: "Tệp Skyward",
    files: "tệp",
    left_suffix: "giây còn lại",
    read_only: "chỉ đọc",
    read_write: "đọc và ghi",
    upload: "Tải lên",
    new_folder: "Thư mục mới",
    pin: "PIN để thay đổi",
    rename: "Đổi tên",
    delete: "Xóa",
    rename_prompt: "Tên mới",
    delete_prompt: "Xóa {name}?",
    folder_prompt: "Tên thư mục",
    empty: "Thư mục này trống",
    loading: "Đang tải…",
    folder_error: "Không đọc được thư mục: ",
    url_title: "Tải gói từ URL",
    url_hint: "Có thể dán một địa chỉ https dài từ điện thoại hoặc máy tính khác vào đây; recovery sẽ tải zip vào Download/ và hiện SHA256 trên màn hình.",
    url_placeholder: "https://example.com/ota/update.zip",
    download: "Tải xuống",
    logs: "Tải nhật ký đã xuất (tar)",
    language: "Ngôn ngữ",
    paste_url: "Hãy dán địa chỉ https trước",
    downloading: "Recovery đang tải xuống",
    done: "Xong",
    failed: "Lỗi: ",
    uploaded: "đã tải lên",
    login: "Đăng nhập bằng tài khoản và mật khẩu hiển thị trên trang «Công cụ mạng» của điện thoại.",
);

/// Every language the recovery's screens speak, in the order of the menu.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Lang {
    De,
    En,
    Es,
    Fr,
    Id,
    It,
    Ja,
    Pl,
    PtBr,
    Ru,
    Tr,
    Uk,
    Vi,
    ZhHans,
    ZhHant,
}

pub const ALL: [Lang; 15] = [
    Lang::De,
    Lang::En,
    Lang::Es,
    Lang::Fr,
    Lang::Id,
    Lang::It,
    Lang::Ja,
    Lang::Pl,
    Lang::PtBr,
    Lang::Ru,
    Lang::Tr,
    Lang::Uk,
    Lang::Vi,
    Lang::ZhHans,
    Lang::ZhHant,
];

impl Lang {
    /// The tag a browser and `<html lang>` use.
    pub fn tag(self) -> &'static str {
        match self {
            Lang::De => "de",
            Lang::En => "en",
            Lang::Es => "es",
            Lang::Fr => "fr",
            Lang::Id => "id",
            Lang::It => "it",
            Lang::Ja => "ja",
            Lang::Pl => "pl",
            Lang::PtBr => "pt-BR",
            Lang::Ru => "ru",
            Lang::Tr => "tr",
            Lang::Uk => "uk",
            Lang::Vi => "vi",
            Lang::ZhHans => "zh-Hans",
            Lang::ZhHant => "zh-Hant",
        }
    }

    /// The language's own name, for the menu.
    pub fn name(self) -> &'static str {
        match self {
            Lang::De => "Deutsch",
            Lang::En => "English",
            Lang::Es => "Español",
            Lang::Fr => "Français",
            Lang::Id => "Bahasa Indonesia",
            Lang::It => "Italiano",
            Lang::Ja => "日本語",
            Lang::Pl => "Polski",
            Lang::PtBr => "Português (Brasil)",
            Lang::Ru => "Русский",
            Lang::Tr => "Türkçe",
            Lang::Uk => "Українська",
            Lang::Vi => "Tiếng Việt",
            Lang::ZhHans => "简体中文",
            Lang::ZhHant => "繁體中文",
        }
    }

    pub fn texts(self) -> &'static Texts {
        match self {
            Lang::De => &DE,
            Lang::En => &EN,
            Lang::Es => &ES,
            Lang::Fr => &FR,
            Lang::Id => &ID,
            Lang::It => &IT,
            Lang::Ja => &JA,
            Lang::Pl => &PL,
            Lang::PtBr => &PT_BR,
            Lang::Ru => &RU,
            Lang::Tr => &TR,
            Lang::Uk => &UK,
            Lang::Vi => &VI,
            Lang::ZhHans => &ZH_HANS,
            Lang::ZhHant => &ZH_HANT,
        }
    }

    /// Read a `?lang=` tag or an `Accept-Language` header, in the order a
    /// browser prefers them. Region tags fall back to their language, and
    /// Chinese script tags pick the right one of the two.
    pub fn pick(asked: &str) -> Lang {
        for part in asked.split(',') {
            let tag = part.split(';').next().unwrap_or("").trim().to_ascii_lowercase();
            if tag.is_empty() {
                continue;
            }
            if let Some(found) = ALL.iter().copied().find(|l| l.tag().to_ascii_lowercase() == tag) {
                return found;
            }
            let main = tag.split('-').next().unwrap_or("");
            let found = match (main, tag.as_str()) {
                ("zh", t) if t.contains("hant") || t.contains("tw") || t.contains("hk") => Some(Lang::ZhHant),
                ("zh", _) => Some(Lang::ZhHans),
                ("pt", t) if t.contains("br") => Some(Lang::PtBr),
                _ => ALL.iter().copied().find(|l| l.tag().split('-').next() == Some(main)),
            };
            if let Some(found) = found {
                return found;
            }
        }
        Lang::En
    }
}

/// The dictionary as JSON for the page's script, with every value escaped
/// so a quotation mark in a language cannot break out of the string.
pub fn json(texts: &Texts) -> String {
    let fields: [(&str, &str); 28] = [
        ("title", texts.title),
        ("files", texts.files),
        ("left_suffix", texts.left_suffix),
        ("read_only", texts.read_only),
        ("read_write", texts.read_write),
        ("upload", texts.upload),
        ("new_folder", texts.new_folder),
        ("pin", texts.pin),
        ("rename", texts.rename),
        ("delete", texts.delete),
        ("rename_prompt", texts.rename_prompt),
        ("delete_prompt", texts.delete_prompt),
        ("folder_prompt", texts.folder_prompt),
        ("empty", texts.empty),
        ("loading", texts.loading),
        ("folder_error", texts.folder_error),
        ("url_title", texts.url_title),
        ("url_hint", texts.url_hint),
        ("url_placeholder", texts.url_placeholder),
        ("download", texts.download),
        ("logs", texts.logs),
        ("language", texts.language),
        ("paste_url", texts.paste_url),
        ("downloading", texts.downloading),
        ("done", texts.done),
        ("failed", texts.failed),
        ("uploaded", texts.uploaded),
        ("login", texts.login),
    ];
    let mut out = String::from("{");
    for (at, (key, value)) in fields.iter().enumerate() {
        if at > 0 {
            out.push(',');
        }
        out.push('"');
        out.push_str(key);
        out.push_str("\":");
        out.push_str(&crate::web::json_string(value));
    }
    out.push('}');
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_language_has_every_word() {
        for lang in ALL {
            let t = lang.texts();
            assert!(!t.title.is_empty() && !t.login.is_empty());
            let j = json(t);
            assert!(j.contains(&format!("\"title\":{}", crate::web::json_string(t.title))), "{} has its title", lang.tag());
            assert!(!j.contains("\"\""), "{} has an empty word", lang.tag());
        }
    }

    #[test]
    fn a_browser_header_picks_the_language_it_reads() {
        assert_eq!(Lang::pick("zh-CN,zh;q=0.9,en;q=0.8"), Lang::ZhHans);
        assert_eq!(Lang::pick("zh-TW"), Lang::ZhHant);
        assert_eq!(Lang::pick("pt-BR,pt;q=0.9"), Lang::PtBr);
        assert_eq!(Lang::pick("fr-FR,fr;q=0.9,en-US;q=0.8"), Lang::Fr);
        assert_eq!(Lang::pick("ja-JP"), Lang::Ja);
        assert_eq!(Lang::pick("xx-YY"), Lang::En, "an unknown language falls back to English");
        assert_eq!(Lang::pick(""), Lang::En);
        assert_eq!(Lang::pick("zh-Hans"), Lang::ZhHans);
    }

    #[test]
    fn a_word_cannot_break_out_of_the_dictionary() {
        assert_eq!(json(&DE).matches("\\\"").count(), 0, "escaped quotes stay quoted");
    }
}
