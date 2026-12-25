//! Sayfalara verilen bilgiler.

use crate::{Icon, Theme};

/// "4,2 GB" gibi yazar.
pub fn size_text(bytes: u64) -> String {
    const UNITS: [&str; 6] = ["B", "KB", "MB", "GB", "TB", "PB"];
    let (mut v, mut i) = (bytes as f64, 0);
    while v >= 999.5 && i < UNITS.len() - 1 {
        v /= 1000.0;
        i += 1;
    }
    let digits = if i < 2 || v >= 99.95 { 0 } else if v >= 9.995 { 1 } else { 2 };
    let mut s = format!("{v:.digits$}");
    if s.contains('.') {
        s = s.trim_end_matches('0').trim_end_matches('.').replace('.', ",");
    }
    format!("{s} {}", UNITS[i])
}

/// Listedeki tek satır.
#[derive(Clone, Debug, PartialEq)]
pub struct Item {
    pub name: String,
    pub detail: String,
    /// 0 ise boyut yerine `detail` gösterilir.
    pub bytes: u64,
    pub picked: bool,
    /// "Akıllı Seç" bunu işaretler.
    pub smart: bool,
    /// Disk haritasından geldiyse oradaki yeri.
    pub(crate) path: Vec<usize>,
}

impl Item {
    /// Önerilen (işaretli gelen) satır.
    pub fn new(name: impl Into<String>, detail: impl Into<String>, bytes: u64) -> Self {
        Self { name: name.into(), detail: detail.into(), bytes, picked: true, smart: true, path: Vec::new() }
    }
    /// İşaretsiz gelen satır.
    pub fn unpicked(mut self) -> Self {
        self.picked = false;
        self.smart = false;
        self
    }
}

/// Sonuç sayfasındaki bir kart ve inceleme sayfasındaki listesi.
#[derive(Clone, Debug)]
pub struct Group {
    pub icon: Icon,
    pub name: String,
    /// Kartın açıklaması.
    pub note: String,
    /// Kartın doğrudan düğmesi: "Temizle", "Kaldır" ...
    pub verb: String,
    /// "güncelleme", "görev" ... Boşsa bölümün birimi kullanılır.
    pub unit: String,
    pub items: Vec<Item>,
    /// Boş değilse kart kendi renginde çizilir.
    pub theme: Option<Theme>,
    /// Özet sayfasındaki onay kutusu.
    pub on: bool,
}

impl Group {
    pub fn new(icon: Icon, name: impl Into<String>, note: impl Into<String>, verb: impl Into<String>, items: Vec<Item>) -> Self {
        Self { icon, name: name.into(), note: note.into(), verb: verb.into(), unit: String::new(), items, theme: None, on: true }
    }
    pub fn theme(mut self, t: Theme) -> Self {
        self.theme = Some(t);
        self
    }
    pub fn unit(mut self, u: impl Into<String>) -> Self {
        self.unit = u.into();
        self
    }
    pub fn picked(&self) -> impl Iterator<Item = &Item> {
        self.items.iter().filter(|i| i.picked)
    }
    pub fn bytes(&self) -> u64 {
        self.items.iter().map(|i| i.bytes).sum()
    }
    pub fn picked_bytes(&self) -> u64 {
        self.picked().map(|i| i.bytes).sum()
    }
}

/// Boyut varsa boyutu, yoksa adedi yazar.
pub(crate) fn amount(bytes: u64, count: usize, unit: &str) -> String {
    if bytes > 0 {
        size_text(bytes)
    } else {
        format!("{count} {unit}")
    }
}

/// Giriş sayfasındaki ek denetim.
#[derive(Clone, Debug)]
pub enum Control {
    /// Açılır seçim (klasör, disk).
    Picker { options: Vec<(Icon, String)>, picked: usize },
    /// Ayar penceresi açan düğme: (ad, açıklama, açık mı).
    Options { label: String, rows: Vec<(String, String, bool)> },
    /// Bağlı hesaplar ve "ekle" düğmesi: (simge, tür, ad).
    Accounts { rows: Vec<(Icon, String, String)>, picked: usize, add: String },
}

/// Disk haritasındaki dosya ya da klasör.
#[derive(Clone, Debug)]
pub struct Node {
    pub name: String,
    pub children: Vec<Node>,
    pub picked: bool,
    /// Kaldırılamaz.
    pub system: bool,
    bytes: u64,
}

impl Node {
    pub fn file(name: impl Into<String>, bytes: u64) -> Self {
        Self { name: name.into(), children: Vec::new(), picked: false, system: false, bytes }
    }
    pub fn folder(name: impl Into<String>, children: Vec<Node>) -> Self {
        Self { name: name.into(), children, picked: false, system: false, bytes: 0 }
    }
    pub fn system(mut self) -> Self {
        self.system = true;
        self
    }
    pub fn size(&self) -> u64 {
        self.bytes + self.children.iter().map(Node::size).sum::<u64>()
    }
    pub(crate) fn at(&self, path: &[usize]) -> Option<&Node> {
        path.iter().try_fold(self, |n, i| n.children.get(*i))
    }
    pub(crate) fn at_mut(&mut self, path: &[usize]) -> Option<&mut Node> {
        path.iter().try_fold(self, |n, i| n.children.get_mut(*i))
    }
    /// İşaretlileri toplar; işaretli klasörün içine ayrıca bakmaz.
    pub(crate) fn marked(&self, path: &mut Vec<usize>, out: &mut Vec<Item>) {
        for (i, c) in self.children.iter().enumerate() {
            path.push(i);
            if c.picked && !c.system {
                let kind = if c.children.is_empty() { "Dosya" } else { "Klasör" };
                let mut item = Item::new(c.name.clone(), kind, c.size());
                item.path = path.clone();
                out.push(item);
            } else {
                c.marked(path, out);
            }
            path.pop();
        }
    }
    pub(crate) fn remove(&mut self, mut paths: Vec<Vec<usize>>) {
        paths.sort();
        for p in paths.into_iter().rev() {
            if let Some((last, parent)) = p.split_last() {
                if let Some(n) = self.at_mut(parent) {
                    if *last < n.children.len() {
                        n.children.remove(*last);
                    }
                }
            }
        }
    }
}

/// Bir bölümün bütün yazıları ve verisi.
#[derive(Clone, Debug)]
pub struct Section {
    pub theme: Theme,
    pub title: String,
    pub subtitle: String,
    pub features: Vec<(Icon, String)>,
    pub control: Option<Control>,
    /// Büyük görselin altındaki küçük satır.
    pub caption: Option<(Icon, String)>,
    pub scan_title: String,
    pub scan_note: String,
    /// Sonuç başlığı; `{}` yerine toplam yazılır.
    pub found: String,
    pub review_all: String,
    pub clean_title: String,
    pub done_title: String,
    pub done_note: String,
    pub empty_title: String,
    pub empty_note: String,
    /// İnceleme sayfasının ana düğmesi.
    pub verb: String,
    /// "öğe", "uygulama", "görev" ...
    pub unit: String,
    pub groups: Vec<Group>,
    /// Bütün bölümleri tek sayfada kartlarla özetler ("Akıllı Bakım"). Tarama
    /// sırasında kartların görünmesi için `groups` baştan (içi boş) verilmelidir.
    pub summary: bool,
    /// Sonuç sayfası disk haritası olur.
    pub map: Option<Node>,
}

impl Section {
    pub fn new(theme: Theme, title: impl Into<String>, subtitle: impl Into<String>) -> Self {
        Self {
            theme,
            title: title.into(),
            subtitle: subtitle.into(),
            features: Vec::new(),
            control: None,
            caption: None,
            scan_title: "Taranıyor…".into(),
            scan_note: String::new(),
            found: "{} bulundu".into(),
            review_all: "Tümünü İncele".into(),
            clean_title: "Temizleniyor…".into(),
            done_title: "Temizlik tamam!".into(),
            done_note: "başarıyla temizlendi".into(),
            empty_title: "Burada yapılacak bir şey yok".into(),
            empty_note: "Her şey yolunda.".into(),
            verb: "Temizle".into(),
            unit: "öğe".into(),
            groups: Vec::new(),
            summary: false,
            map: None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sizes_read_well() {
        assert_eq!(size_text(0), "0 B");
        assert_eq!(size_text(999), "999 B");
        assert_eq!(size_text(4_200_000_000), "4,2 GB");
        assert_eq!(size_text(12_340_000), "12,3 MB");
        assert_eq!(size_text(999_600_000), "1 GB");
        assert_eq!(size_text(500_000_000), "500 MB");
        assert_eq!(size_text(1_000_000_000), "1 GB");
    }

    #[test]
    fn marked_nodes_are_collected_and_removed() {
        let mut root = Node::folder("Disk", vec![
            Node::folder("A", vec![Node::file("a1", 5), Node::file("a2", 7)]),
            Node::file("b", 11),
            Node::file("sistem", 100).system(),
        ]);
        root.children[0].children[1].picked = true;
        root.children[1].picked = true;
        root.children[2].picked = true;
        let mut out = Vec::new();
        root.marked(&mut Vec::new(), &mut out);
        assert_eq!(out.iter().map(|i| i.name.as_str()).collect::<Vec<_>>(), ["a2", "b"]);
        root.remove(out.into_iter().map(|i| i.path).collect());
        assert_eq!(root.size(), 105);
    }
}
