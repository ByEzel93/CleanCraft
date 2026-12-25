//! Vitrindeki örnek bölümler ve uydurma veriler. Kendi projende bunların
//! yerine gerçek sonuçlarını verirsin.

use buton3d::pages::{Activity, Carousel, Control, Group, Item, Node, Section, Slice, Slide, Tool, Tools};
use buton3d::{hex, Icon, Theme};

const MB: u64 = 1_000_000;
const GB: u64 = 1_000_000_000;

pub const ACTIVITY: Theme = Theme { name: "Etkinliğim", icon: Icon::Chart, ..Theme::PLUM };
pub const MAIL: Theme = Theme { name: "E-posta Temizliği", icon: Icon::Mail, ..Theme::SKY };

fn it(name: &str, detail: &str, bytes: u64) -> Item {
    Item::new(name, detail, bytes)
}

fn no(name: &str, detail: &str, bytes: u64) -> Item {
    Item::new(name, detail, bytes).unpicked()
}

fn features(list: &[(Icon, &str)]) -> Vec<(Icon, String)> {
    list.iter().map(|(i, s)| (*i, s.to_string())).collect()
}

/// Sol menüdeki sekiz bölüm ve en sonda e-posta aracı.
pub fn sections() -> Vec<Section> {
    vec![
        Section {
            features: features(&[(Icon::Search, "Hızlı Tarama"), (Icon::Shield, "Güvenlik Kontrolü"), (Icon::Bolt, "Hız Ayarı")]),
            scan_title: "Bilgisayarına bakılıyor…".into(),
            found: "İşler hazır. Bak neler bulduk:".into(),
            clean_title: "Bakım yapılıyor…".into(),
            done_title: "Harika! Bilgisayarın çok iyi durumda.".into(),
            done_note: "tamamlandı".into(),
            summary: true,
            ..Section::new(Theme::VIOLET, "Akıllı Bakım", "Temel işleri tek dokunuşla halleden hızlı bakım.")
        },
        Section {
            features: features(&[(Icon::Trash, "Sistem Çöpü"), (Icon::Spark, "Yapay Zekâ Artıkları"), (Icon::Mail, "Posta Ekleri"), (Icon::Crate, "Çöp Kutuları")]),
            scan_title: "Çöpler aranıyor…".into(),
            scan_note: "Gereksiz dosyalara bakılıyor.".into(),
            found: "{} gereksiz dosya bulundu".into(),
            review_all: "Bütün Çöpleri İncele".into(),
            clean_title: "Çöpler temizleniyor…".into(),
            empty_title: "Tertemiz!".into(),
            empty_note: "Temizlenecek gereksiz dosya yok.".into(),
            ..Section::new(Theme::GREEN, "Temizlik", "Gereksiz dosyaları temizle, bilgisayarın hızlansın ve yer açılsın.")
        },
        Section {
            features: features(&[(Icon::Bug, "Zararlı Temizliği"), (Icon::Shield, "Gizlilik Kontrolü"), (Icon::Lock, "Uygulama İzinleri")]),
            control: Some(Control::Options {
                label: "Taramayı Ayarla".into(),
                rows: vec![
                    ("Derin tarama".into(), "Daha uzun sürer, her klasöre bakar.".into(), false),
                    ("Posta eklerine bak".into(), "Gelen ekler de taranır.".into(), true),
                    ("Bağlı disklere bak".into(), "Harici diskler ve bellekler.".into(), false),
                ],
            }),
            scan_title: "Tehditler aranıyor…".into(),
            scan_note: "Zararlı yazılım ve gizlilik açıklarına bakılıyor.".into(),
            found: "Gözden geçirilecek {} var".into(),
            review_all: "Bulunanları İncele".into(),
            clean_title: "Tehditler kaldırılıyor…".into(),
            done_title: "Kaldırma tamam!".into(),
            done_note: "güvenle kaldırıldı".into(),
            empty_title: "Bilgisayarın güvende".into(),
            empty_note: "Zararlı yazılım ya da açık bulunamadı.".into(),
            verb: "Kaldır".into(),
            ..Section::new(Theme::MAGENTA, "Koruma", "Bilgisayarını tehditlere ve güvenlik açıklarına karşı kontrol et.")
        },
        Section {
            features: features(&[(Icon::Wrench, "Bakım İşleri"), (Icon::Power, "Açılışta Çalışanlar"), (Icon::Rocket, "Arka Plan İşleri")]),
            scan_title: "Sistem inceleniyor…".into(),
            scan_note: "Hızlandıracak işler hazırlanıyor.".into(),
            found: "Önerilen {} hazır".into(),
            review_all: "Bütün İşleri Gör".into(),
            clean_title: "İşler çalışıyor…".into(),
            done_title: "İşler bitti!".into(),
            done_note: "başarıyla tamamlandı".into(),
            empty_title: "Önerilecek iş yok".into(),
            empty_note: "Bilgisayarın zaten çok iyi durumda.".into(),
            verb: "Çalıştır".into(),
            unit: "iş".into(),
            ..Section::new(Theme::ORANGE, "Performans", "Önerilen bakımlarla bilgisayarın hep en iyi halinde kalsın.")
        },
        Section {
            features: features(&[(Icon::Crate, "Uygulama Kaldırma"), (Icon::Up, "Uygulama Güncelleme"), (Icon::Puzzle, "Geride Kalanlar")]),
            scan_title: "Uygulamalar taranıyor…".into(),
            scan_note: "Uygulamalara, güncellemelere ve artıklara bakılıyor.".into(),
            found: "Uygulamalarda {} incelenebilir".into(),
            review_all: "Uygulamalarımı Yönet".into(),
            clean_title: "Uygulamalar düzenleniyor…".into(),
            done_title: "İş tamam!".into(),
            done_note: "başarıyla tamamlandı".into(),
            verb: "Uygula".into(),
            ..Section::new(Theme::BLUE, "Uygulamalar", "Uygulamalarını yönet: kaldır, güncelle ya da eski artıklarını sil.")
        },
        Section {
            features: features(&[(Icon::Folder, "Büyük Dosyalar"), (Icon::Copy, "Kopyalar"), (Icon::Photo, "Benzer Fotoğraflar"), (Icon::Down, "İndirilenler")]),
            control: Some(Control::Picker { options: features(&[(Icon::Folder, "Ana Klasör"), (Icon::Down, "İndirilenler"), (Icon::Photo, "Resimler")]), picked: 0 }),
            scan_title: "Dosyalar karıştırılıyor…".into(),
            scan_note: "Kopyalara ve gereksiz olabilecek dosyalara bakılıyor.".into(),
            found: "{} dağınık dosya bulundu".into(),
            review_all: "Bütün Dosyaları İncele".into(),
            clean_title: "Dosyalar kaldırılıyor…".into(),
            done_title: "Kaldırma tamam!".into(),
            done_note: "başarıyla kaldırıldı".into(),
            empty_title: "Nasıl bu kadar düzenli tuttun?".into(),
            empty_note: "Dağınıklık bulunamadı.".into(),
            verb: "Kaldır".into(),
            ..Section::new(Theme::TEAL, "Dağınıklık", "Dosyalarını elden geçir, birkaç tıkla dağınıklığı azalt.")
        },
        Section {
            features: features(&[(Icon::Disk, "Görsel Disk Haritası"), (Icon::Search, "Gizli Kalmış Dosyalar"), (Icon::Folder, "Büyük Klasörler")]),
            control: Some(Control::Picker { options: features(&[(Icon::Disk, "Ana Disk"), (Icon::Disk, "Yedek Disk"), (Icon::Folder, "Klasör Seç…")]), picked: 0 }),
            scan_title: "Disk haritası çiziliyor…".into(),
            scan_note: "En çok yer kaplayan klasörler ölçülüyor.".into(),
            clean_title: "Dosyalar kaldırılıyor…".into(),
            done_title: "Kaldırma tamam!".into(),
            done_note: "başarıyla kaldırıldı".into(),
            empty_title: "Çizilemeyecek kadar boş…".into(),
            empty_note: "Daha dolu bir klasör seçmeyi dene.".into(),
            verb: "Kaldır".into(),
            ..Section::new(Theme::INDIGO, "Disk Haritası", "Diskte en çok neyin yer kapladığını gör ve hızlıca yer aç.")
        },
        Section {
            control: Some(Control::Accounts { rows: vec![(Icon::Cloud, "Bulut hesabı".into(), "ornek@eposta.com".into())], picked: 0, add: "Başka Bulut Ekle".into() }),
            caption: Some((Icon::Shield, "Güvenli bağlantı".into())),
            scan_title: "Bulut taranıyor…".into(),
            scan_note: "Büyük ve kullanılmayan bulut dosyalarına bakılıyor.".into(),
            found: "Bulutta {} dosya bulundu".into(),
            review_all: "Bütün Dosyaları İncele".into(),
            clean_title: "Bulut dosyaları kaldırılıyor…".into(),
            done_title: "Kaldırma tamam!".into(),
            done_note: "buluttan kaldırıldı".into(),
            empty_title: "Nasıl bu kadar düzenli tuttun?".into(),
            empty_note: "Gösterilecek bulut dosyası yok.".into(),
            verb: "Kaldır".into(),
            ..Section::new(Theme::SKY, "Bulut Temizliği", "Bulut dosyalarını topla, yer aç ve depolamanı kontrol altında tut.")
        },
        Section {
            features: features(&[(Icon::Mail, "Tanıtım Postaları"), (Icon::Bell, "Bülten Abonelikleri"), (Icon::Trash, "Eski Postalar")]),
            scan_title: "Posta kutusu taranıyor…".into(),
            scan_note: "Tanıtımlara ve bültenlere bakılıyor.".into(),
            found: "Gelen kutusunda {} gereksiz".into(),
            review_all: "Bütün Postaları İncele".into(),
            clean_title: "Postalar temizleniyor…".into(),
            unit: "posta".into(),
            ..Section::new(MAIL, "E-posta Temizliği", "Gelen kutunu boşalt, istemediğin bültenlerden çık.")
        },
    ]
}

/// Bölümün örnek tarama sonucu.
pub fn groups(section: usize) -> Vec<Group> {
    match section {
        0 => vec![
            Group::new(Icon::Trash, "Temizlik", "temizlenecek", "", junk().into_iter().flat_map(|g| g.items).collect()).theme(Theme::GREEN),
            Group::new(Icon::Shield, "Koruma", "kaldırılacak", "", vec![it("Reklam eklentisi", "Reklam yazılımı", 0), it("Sahte güncelleyici", "Truva atı", 0)]).unit("tehdit").theme(Theme::MAGENTA),
            Group::new(Icon::Bolt, "Performans", "çalıştırılacak", "", tasks()).unit("iş").theme(Theme::ORANGE),
            Group::new(Icon::Up, "Uygulamalar", "kurulacak", "", updates()).unit("güncelleme").theme(Theme::BLUE),
            Group::new(Icon::Copy, "Dağınıklık", "kopya indirme kaldırılacak", "", vec![it("Sunum (1).key", "İndirilenler", 412 * MB), it("Fatura (2).pdf", "İndirilenler", 3 * MB), it("Tatil (1).zip", "İndirilenler", 820 * MB)])
                .theme(Theme::TEAL),
        ],
        1 => junk(),
        2 => vec![
            Group::new(Icon::Bug, "Zararlı Yazılım", "Korunmak için bunları en kısa zamanda kaldır.", "Kaldır", vec![it("Reklam eklentisi", "Reklam yazılımı", 0), it("Sahte güncelleyici", "Truva atı", 0)]).unit("tehdit"),
            Group::new(
                Icon::Browser,
                "Tarayıcı Verileri",
                "Yer açmak ve gizliliğini korumak için tarayıcı verilerini sil.",
                "Kaldır",
                vec![it("Çerezler", "1.284 kayıt", 0), it("Gezinme geçmişi", "3.920 kayıt", 0), it("İndirme geçmişi", "214 kayıt", 0), no("Kayıtlı parolalar", "38 kayıt", 0), no("Açık sekmeler", "12 kayıt", 0)],
            ),
            Group::new(
                Icon::Lock,
                "Uygulama İzinleri",
                "Kameraya, mikrofona ve dosyalarına kimlerin eriştiğine bak.",
                "",
                vec![no("Görüşme uygulaması", "Kamera, mikrofon", 0), no("Not defteri", "Belgeler", 0), no("Ekran kaydedici", "Ekran kaydı", 0)],
            )
            .unit("izin"),
            Group::new(Icon::Clock, "Son Kullanılanlar", "Son açtığın belge ve uygulamaların izlerini temizle.", "Kaldır", vec![it("Son belgeler", "48 kayıt", 0), it("Son uygulamalar", "20 kayıt", 0)]).unit("liste"),
        ],
        3 => vec![
            Group::new(Icon::Wrench, "Haftalık Bakım", "Haftalık bakım işlerin hazır, tek seferde çalıştır.", "Çalıştır", tasks()),
            Group::new(Icon::Chip, "Belleği Boşalt", "Çalışan uygulamalara daha çok yer aç.", "Boşalt", vec![it("Bellek", "3,2 GB boşaltılabilir", 0)]),
            Group::new(
                Icon::Power,
                "Açılışta Çalışanlar",
                "Bilgisayar açılınca kendiliğinden başlayan uygulamalar.",
                "",
                vec![no("Müzik çalar", "Açılışta başlar", 0), no("Yedekleme", "Açılışta başlar", 0), no("Mesajlaşma", "Açılışta başlar", 0)],
            )
            .unit("uygulama"),
            Group::new(Icon::Rocket, "Arka Plan İşleri", "Sen görmesen de çalışan yardımcı programlar.", "", vec![no("Güncelleme yardımcısı", "Arka planda", 0), no("Eşitleme servisi", "Arka planda", 0)]).unit("program"),
        ],
        4 => vec![
            Group::new(
                Icon::Crate,
                "Kullanılmayanlar",
                "Bunları altı aydır açmadın ama yer kaplıyorlar.",
                "Kaldır",
                vec![no("Eski oyun", "8 ay önce", 12 * GB + 400 * MB), no("Video düzenleyici", "11 ay önce", 3 * GB + 100 * MB), no("Çizim programı", "7 ay önce", 940 * MB)],
            )
            .unit("uygulama"),
            Group::new(Icon::Up, "Güncellemeler", "Yeni özellikler ve düzeltmeler için güncelle.", "Güncelle", updates()).unit("güncelleme"),
            Group::new(Icon::Puzzle, "Geride Kalanlar", "Kaldırdığın uygulamalardan kalan dosyalar.", "Kaldır", vec![it("Eski oyun ayarları", "Destek dosyaları", 284 * MB), it("Tarayıcı artıkları", "Önbellek", 126 * MB), it("Yazıcı sürücüsü", "Destek dosyaları", 61 * MB)]),
            Group::new(Icon::Disk, "Kurulum Dosyaları", "İşi bitmiş kurulum dosyalarını sil.", "Kaldır", vec![it("Ofis kurulumu.dmg", "İndirilenler", GB + 800 * MB), it("Müzik kurulumu.dmg", "İndirilenler", 210 * MB)]),
        ],
        5 => vec![
            Group::new(
                Icon::Folder,
                "Büyük ve Eski Dosyalar",
                "Unutmuş olabileceğin büyük dosyalara bir göz at.",
                "",
                vec![no("Tatil videosu.mov", "14 ay önce", 8 * GB + 200 * MB), no("Yedek 2023.zip", "2 yıl önce", 5 * GB + 640 * MB), no("Ders kaydı.mp4", "9 ay önce", 2 * GB + 310 * MB), no("Proje arşivi.zip", "1 yıl önce", GB + 90 * MB)],
            ),
            Group::new(Icon::Copy, "Kopyalar", "Aynı dosyanın gereksiz kopyalarını sil.", "Kaldır", vec![it("Sunum kopyası.key", "2 kopya", 824 * MB), it("Albüm kopyası", "3 kopya", 640 * MB), it("Sözleşme (1).pdf", "2 kopya", 6 * MB)]),
            Group::new(Icon::Photo, "Benzer Fotoğraflar", "Neredeyse aynı olan karelerden fazlalarını seç.", "Kaldır", vec![it("Gün batımı serisi", "12 kare", 148 * MB), it("Doğum günü serisi", "8 kare", 96 * MB)]),
            Group::new(Icon::Down, "İndirilenler", "Artık gerekmeyen indirmeleri kaldır.", "Kaldır", vec![it("Harita verisi.zip", "Tarayıcı", GB + 200 * MB), it("Kullanım kılavuzu.pdf", "Tarayıcı", 48 * MB), no("Bordro.pdf", "Posta", 2 * MB)]),
        ],
        7 => vec![
            Group::new(Icon::Cloud, "Büyük Bulut Dosyaları", "Yer açmak için bunları gözden geçirmeni öneriyoruz.", "", vec![no("Düğün videosu.mov", "Yalnızca bulutta", 6 * GB + 800 * MB), no("Fotoğraf arşivi.zip", "Yalnızca bulutta", 4 * GB + 100 * MB)]),
            Group::new(Icon::Disk, "Bu Bilgisayarda da Duranlar", "Yalnızca bulutta kalırlarsa diskinde yer açılır.", "Buluta Bırak", vec![it("Müzik koleksiyonu", "Bilgisayarda ve bulutta", 2 * GB + 700 * MB), it("Eski projeler", "Bilgisayarda ve bulutta", GB + 300 * MB)]),
        ],
        8 => vec![
            Group::new(Icon::Mail, "Tanıtım Postaları", "Mağaza ve kampanya postaları.", "Sil", vec![it("Giyim mağazası", "214 posta", 0), it("Market kampanyaları", "168 posta", 0), it("Seyahat fırsatları", "97 posta", 0)]).unit("gönderen"),
            Group::new(Icon::Bell, "Bültenler", "Artık okumadığın abonelikler.", "Abonelikten Çık", vec![it("Teknoloji bülteni", "Haftalık", 0), no("Haber özeti", "Günlük", 0)]).unit("abonelik"),
            Group::new(Icon::Clock, "Eski Postalar", "İki yıldan eski, açılmamış postalar.", "Sil", vec![it("Açılmamış postalar", "1.120 posta", 0)]).unit("grup"),
        ],
        _ => Vec::new(),
    }
}

fn junk() -> Vec<Group> {
    vec![
        Group::new(
            Icon::Trash,
            "Sistem Çöpü",
            "Önbellekler, kayıtlar ve geçici dosyalar. Silmek güvenlidir.",
            "Temizle",
            vec![
                it("Uygulama önbelleği", "Önbellek", GB + 860 * MB),
                it("Tarayıcı önbelleği", "Önbellek", 740 * MB),
                it("Sistem kayıtları", "Kayıt", 312 * MB),
                it("Kullanılmayan dil dosyaları", "Dil", 188 * MB),
                it("Geçici dosyalar", "Geçici", 96 * MB),
                no("Eski güncelleme dosyaları", "Güncelleme", 640 * MB),
                it("Bozuk ayar dosyaları", "Ayar", 4 * MB),
                it("Önizleme görselleri", "Önbellek", 72 * MB),
                it("Yazı tipi önbelleği", "Önbellek", 18 * MB),
                it("Belge sürümleri", "Sürüm", 54 * MB),
                it("Çökme raporları", "Kayıt", 11 * MB),
            ],
        ),
        Group::new(Icon::Spark, "Yapay Zekâ Artıkları", "Yapay zekâ araçlarının önbellekleri ve modelleri.", "Temizle", vec![it("Model önbelleği", "Önbellek", GB + 120 * MB), no("Yerel dil modeli", "Model", 4 * GB + 700 * MB), it("Araç kayıtları", "Kayıt", 42 * MB)]),
        Group::new(Icon::Mail, "Posta Ekleri", "Diske inmiş eski posta ekleri.", "Temizle", vec![it("PDF ekleri", "86 dosya", 164 * MB), it("Resim ekleri", "142 dosya", 238 * MB)]),
        Group::new(Icon::Crate, "Çöp Kutuları", "Çöp kutusunda bekleyen dosyalar.", "Boşalt", vec![it("Ana diskin çöpü", "31 dosya", 520 * MB), it("Harici diskin çöpü", "4 dosya", 88 * MB)]),
    ]
}

fn tasks() -> Vec<Item> {
    vec![it("Ad çözümleme önbelleğini boşalt", "Ağ", 0), it("Aramayı yeniden dizinle", "Arama", 0), it("Bakım komutlarını çalıştır", "Sistem", 0), it("Postayı hızlandır", "Posta", 0)]
}

fn updates() -> Vec<Item> {
    vec![it("Tarayıcı", "131 → 132", 0), it("Kod düzenleyici", "1.95 → 1.96", 0), it("Müzik çalar", "4.2 → 4.3", 0)]
}

/// Disk haritasının örnek ağacı.
pub fn disk() -> Node {
    let f = Node::file;
    Node::folder(
        "Ana Disk",
        vec![
            Node::folder(
                "Kullanıcı",
                vec![
                    Node::folder("Filmler", vec![f("Tatil videosu.mov", 38 * GB), f("Düğün.mp4", 21 * GB), f("Ders kaydı.mp4", 9 * GB), f("Kısa film.mov", 4 * GB)]),
                    Node::folder("Resimler", vec![f("Fotoğraf arşivi", 42 * GB), f("Taramalar", 3 * GB), f("Ekran görüntüleri", 2 * GB)]),
                    Node::folder("Belgeler", vec![f("Proje arşivi.zip", 11 * GB), f("Sunumlar", 4 * GB), f("Sözleşmeler", 900 * MB)]),
                    Node::folder("İndirilenler", vec![f("Harita verisi.zip", 7 * GB), f("Kurulum.dmg", 3 * GB), f("Müzik.zip", GB)]),
                    Node::folder("Müzik", vec![f("Koleksiyon", 14 * GB), f("Kayıtlar", 2 * GB)]),
                    f("Masaüstü", 5 * GB),
                ],
            ),
            Node::folder(
                "Uygulamalar",
                vec![f("Eski oyun", 24 * GB), f("Video düzenleyici", 13 * GB), f("Ofis paketi", 8 * GB), f("Çizim programı", 5 * GB), f("Tarayıcı", GB), f("Müzik çalar", 600 * MB), f("Not defteri", 220 * MB)],
            ),
            Node::folder("Kitaplık", vec![f("Uygulama destek", 26 * GB), f("Önbellekler", 12 * GB), f("Yazı tipleri", 2 * GB), f("Kayıtlar", 900 * MB)]),
            f("Sistem", 31 * GB).system(),
            Node::folder("Ortak", vec![f("Paylaşılan", 6 * GB), f("Yedekler", 9 * GB)]),
            f("Sanal bellek", 4 * GB).system(),
        ],
    )
}

/// Araçlar sayfası. İkinci değer, düğmenin açtığı bölüm.
pub fn tools() -> (Tools, Vec<Target>) {
    let list: [(Theme, Icon, &str, &str, &str, bool, Target); 12] = [
        (Theme::MAGENTA, Icon::Browser, "Tarayıcı Bakımı", "Sekmeleri yönet, bellek kullanımını azalt, tarayıcın akıcı çalışsın.", "Daha Fazla", true, Target::Browser),
        (Theme::VIOLET, Icon::Brush, "Ekran Silme Modu", "Ekranını silerken tuşlara yanlışlıkla basılmasın diye her şeyi karartır.", "Aç", true, Target::Wipe),
        (MAIL, Icon::Mail, "E-posta Temizliği", "Gelen kutunu boşalt, istemediğin bültenlerden çık.", "Bağlan", true, Target::Section(8)),
        (Theme::GREEN, Icon::Spark, "Yapay Zekâ Artıkları", "Yapay zekâ araçlarının önbelleklerini ve eski modellerini sil.", "Tara", true, Target::Section(1)),
        (Theme::BLUE, Icon::Puzzle, "Geride Kalanlar", "Kaldırılmış uygulamalardan kalan dosyaları bul ve sil.", "Tara", false, Target::Section(4)),
        (Theme::BLUE, Icon::Up, "Uygulama Güncelleme", "Uygulamalarının en yeni sürümlerini takip et.", "Tara", false, Target::Section(4)),
        (Theme::TEAL, Icon::Copy, "Kopya Bulucu", "Aynı dosyanın fazladan kopyalarını bul.", "Tara", false, Target::Section(5)),
        (Theme::TEAL, Icon::Photo, "Benzer Fotoğraflar", "Neredeyse aynı kareleri yan yana gör, fazlaları sil.", "Tara", false, Target::Section(5)),
        (Theme::MAGENTA, Icon::Bug, "Zararlı Bulucu", "Bilgisayarında gizlenen tehditleri ara.", "Tara", false, Target::Section(2)),
        (Theme::MAGENTA, Icon::Lock, "Uygulama İzinleri", "Kamera, mikrofon ve dosya izinlerini gözden geçir.", "Tara", false, Target::Section(2)),
        (Theme::ORANGE, Icon::Wrench, "Bakım İşleri", "Önerilen bakım işlerini tek seferde çalıştır.", "Tara", false, Target::Section(3)),
        (Theme::INDIGO, Icon::Disk, "Disk Haritası", "Diskte neyin yer kapladığını kürelerle gör.", "Tara", false, Target::Section(6)),
    ];
    let mut to = Vec::new();
    let mut tools = Vec::new();
    for (theme, icon, name, note, button, new, target) in list {
        tools.push(Tool { theme, icon, name: name.into(), note: note.into(), button: button.into(), new });
        to.push(target);
    }
    (Tools::new(Theme::PLUM, "Araçlarım", "Tek bir işe odaklı küçük araçlar: temizle, koru, birkaç tıkla bakım yap.", tools), to)
}

#[derive(Clone, Copy)]
pub enum Target {
    Section(usize),
    Browser,
    Wipe,
}

pub fn browser() -> Carousel {
    let s = |icon, title: &str, note: &str| Slide { icon, title: title.into(), note: note.into() };
    Carousel::new(
        Theme::MAGENTA,
        "İleri",
        "Başla",
        vec![
            s(Icon::Chart, "Tarayıcını ne yavaşlatıyor, gör", "Her sekmenin ne kadar bellek ve işlemci kullandığı yan yana görünür."),
            s(Icon::Copy, "Eski ve kopya sekmeleri kapat", "Uzun süredir bakmadığın sekmeler tek tıkla toplanır."),
            s(Icon::Apps, "Bütün sekmeler tek yerde", "Ara, sırala ve istediğini hemen bul."),
            s(Icon::Shield, "Kontrol hep sende", "Yalnızca öneride bulunur, onayın olmadan hiçbir şeyi kapatmaz."),
        ],
    )
}

pub fn activity() -> Activity {
    let s = |name: &str, bytes, c| Slice { name: name.into(), bytes, color: hex(c) };
    let mut a = Activity::new(ACTIVITY, "Etkinliğim", "Temmuz 2026'dan beri");
    a.minutes = 1475;
    a.month_minutes = 210;
    a.history = vec![0.18, 0.34, 0.30, 0.62, 0.55, 1.0];
    a.months = ["Tem", "Ağu", "Eyl", "Eki", "Kas", "Ara"].map(Into::into).to_vec();
    a.storage = vec![s("Sistem çöpü", 48 * GB, 0x54FFA3), s("Uygulamalar", 31 * GB, 0x54B7FF), s("Kişisel dosyalar", 22 * GB, 0x54FFCC)];
    a.month_bytes = 12 * GB;
    a.scanned = 1_284_310;
    a.threats = [("Reklam eklentisi", "12 Ara"), ("Sahte güncelleyici", "3 Kas"), ("Casus araç çubuğu", "19 Ağu")].map(|(a, b)| (a.into(), b.into())).to_vec();
    a.clouds = vec![s("Birinci bulut", 9 * GB, 0x55B8FF), s("İkinci bulut", 5 * GB, 0x8692FF), s("Üçüncü bulut", 2 * GB, 0x97FEF2)];
    a
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_scanned_section_has_results() {
        let n = sections().len();
        for i in (0..n).filter(|i| *i != 6) {
            assert!(groups(i).iter().all(|g| !g.items.is_empty()) && !groups(i).is_empty(), "bölüm {i}");
        }
        assert!(disk().size() > 100 * GB);
        let (t, to) = tools();
        assert_eq!(t.tools.len(), to.len());
        assert!(to.iter().all(|x| !matches!(x, Target::Section(i) if *i >= n)));
    }
}
