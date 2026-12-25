//! Sayfalara verilen bilgiler.

use crate::{Icon, Theme};
use std::collections::HashSet;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};

static COMMA: AtomicBool = AtomicBool::new(true);

/// Sayıların ondalığı virgülle mi ("4,2"), noktayla mı ("4.2") yazılsın.
pub fn decimal_comma(on: bool) {
    COMMA.store(on, Relaxed);
}

pub(crate) fn comma() -> bool {
    COMMA.load(Relaxed)
}

/// "4,2 GB" gibi yazar.
pub fn size_text(bytes: u64) -> String {
    const UNITS: [&str; 6] = ["B", "KB", "MB", "GB", "TB", "PB"];
    let (mut v, mut i) = (bytes as f64, 0);
    while v >= 999.5 && i < UNITS.len() - 1 {
        v /= 1000.0;
        i += 1;
    }
    let digits = if i < 2 || v >= 99.95 {
        0
    } else if v >= 9.995 {
        1
    } else {
        2
    };
    let mut s = format!("{v:.digits$}");
    if s.contains('.') {
        s = s.trim_end_matches('0').trim_end_matches('.').to_owned();
        if COMMA.load(Relaxed) {
            s = s.replace('.', ",");
        }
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
    /// Yalnızca gösterilir, seçilemez.
    pub locked: bool,
    /// Uygulamanın kendi numarası; [`Event::Reveal`](super::Event::Reveal) ile geri gelir.
    pub tag: usize,
    /// Satırın üstünde bekleyince çıkan yazı. Boş değilse sağ tık menüsü de açılır.
    pub tip: String,
    /// Gösterilecek dosyası yoktur, sağ tık menüsü açılmaz.
    pub no_file: bool,
    /// Birlikte görünen satırların ortak numarası; 0 ise satır tek başınadır.
    /// Boyuta göre sıralarken takım dağılmaz, satırları verildikleri sırada kalır.
    pub set: usize,
    /// Simgenin yerinde görünen küçük resim.
    pub picture: Option<egui::load::SizedTexture>,
    /// Tarihe göre sıralamak için, saniye olarak.
    pub date: Option<i64>,
    /// Satırın uyduğu süzgeçler: `n`. bit, [`Group::filters`] içindeki `n`. süzgeçtir.
    pub fits: u64,
    /// Sağ tık menüsünde "Yok Say" da çıkar.
    pub ignorable: bool,
}

impl Item {
    /// Önerilen (işaretli gelen) satır.
    pub fn new(name: impl Into<String>, detail: impl Into<String>, bytes: u64) -> Self {
        Self {
            name: name.into(),
            detail: detail.into(),
            bytes,
            picked: true,
            smart: true,
            locked: false,
            tag: 0,
            tip: String::new(),
            no_file: false,
            set: 0,
            picture: None,
            date: None,
            fits: 0,
            ignorable: false,
        }
    }
    /// İşaretsiz gelen satır.
    pub fn unpicked(mut self) -> Self {
        self.picked = false;
        self.smart = false;
        self
    }
    /// Görünen ama seçilemeyen satır.
    pub fn locked(mut self) -> Self {
        self.locked = true;
        self.unpicked()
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
    /// Bu iş daha yapılmadı: özet kartında yalnızca "yakında" yazar.
    pub soon: bool,
    /// Seçilen satırlar kaldırılmaz, başka yerde açılır: onay sorulmaz, temizliğe girmezler.
    /// Bütün satırlar kilitliyse kartın düğmesi seçim beklemeden açar.
    /// Bkz. [`Event::Open`](super::Event::Open).
    pub opens: bool,
    /// Listeyi daraltan süzgeçler: başlık ve ad. Başlığı aynı olanlar art arda durur, en çok 64 tane.
    pub filters: Vec<[String; 2]>,
}

/// Listenin sırası.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Sort {
    #[default]
    Size,
    Name,
    Date,
}

/// Görünecek satırların sırası. Birlikte görünen satırlar dağılmaz: yerlerini toplam boyutları, ilk adları ya da
/// en yeni tarihleri belirler; içlerinden biri uyuyorsa kalacak olan da görünür. `turned` sırayı ters çevirir.
pub(crate) fn order(items: &[Item], by: Sort, turned: bool, fits: impl Fn(&Item) -> bool) -> Vec<usize> {
    let mut teams: Vec<Vec<usize>> = Vec::new();
    let mut places: std::collections::HashMap<usize, usize> = std::collections::HashMap::new();
    for (i, item) in items.iter().enumerate() {
        match places.get(&item.set).filter(|_| item.set > 0) {
            Some(team) => teams[*team].push(i),
            None => {
                places.insert(item.set, teams.len());
                teams.push(vec![i]);
            }
        }
    }
    teams.retain_mut(|team| {
        let any = team.iter().any(|i| fits(&items[*i]));
        team.retain(|i| fits(&items[*i]) || (any && items[*i].locked));
        any
    });
    match by {
        Sort::Size => teams.sort_by_cached_key(|t| std::cmp::Reverse(t.iter().map(|i| items[*i].bytes).sum::<u64>())),
        Sort::Name => teams.sort_by_cached_key(|t| items[t[0]].name.to_lowercase()),
        // Tarihi olmayan sona kalır.
        Sort::Date => teams.sort_by_cached_key(|t| std::cmp::Reverse(t.iter().filter_map(|i| items[*i].date).max())),
    }
    if turned {
        teams.reverse();
    }
    teams.into_iter().flatten().collect()
}

impl Group {
    pub fn new(icon: Icon, name: impl Into<String>, note: impl Into<String>, verb: impl Into<String>, items: Vec<Item>) -> Self {
        Self {
            icon,
            name: name.into(),
            note: note.into(),
            verb: verb.into(),
            unit: String::new(),
            items,
            theme: None,
            on: true,
            soon: false,
            opens: false,
            filters: Vec::new(),
        }
    }
    pub fn theme(mut self, t: Theme) -> Self {
        self.theme = Some(t);
        self
    }
    pub fn unit(mut self, u: impl Into<String>) -> Self {
        self.unit = u.into();
        self
    }
    pub fn opens(mut self) -> Self {
        self.opens = true;
        self
    }
    /// Kartın düğmesine basılabilir mi?
    pub(crate) fn ready(&self) -> bool {
        self.picked().count() > 0 || (self.opens && self.free() == 0)
    }
    /// Seçilebilen satır sayısı.
    pub fn free(&self) -> usize {
        self.items.iter().filter(|i| !i.locked).count()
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
    /// Bir klasör işaretliyse içindeki her şey onunla gider.
    pub picked: bool,
    /// Kendisi kaldırılamaz.
    pub system: bool,
    /// Uygulamanın kendi numarası; haritadaki öğeler bununla ayrılır.
    pub tag: usize,
    /// Dosya ya da klasör değil, bir toplam: üstünde bekleyince bu yazı çıkar.
    pub note: String,
    /// İçindekilerle birlikte.
    bytes: u64,
    /// İçinde kaldırılabilen bir şey vardır.
    opens: bool,
}

impl Node {
    pub fn file(name: impl Into<String>, bytes: u64) -> Self {
        Self { name: name.into(), children: Vec::new(), picked: false, system: false, tag: 0, note: String::new(), bytes, opens: false }
    }
    pub fn folder(name: impl Into<String>, children: Vec<Node>) -> Self {
        let bytes = children.iter().map(|c| c.bytes).sum();
        let opens = children.iter().any(|c| !c.system || c.opens);
        Self { children, opens, ..Self::file(name, bytes) }
    }
    pub fn system(mut self) -> Self {
        self.system = true;
        self
    }
    pub fn tag(mut self, tag: usize) -> Self {
        self.tag = tag;
        self
    }
    /// Kendi yeri olmayan bir toplam: küçük dosyalar, görünmeyen alan.
    pub fn note(mut self, note: impl Into<String>) -> Self {
        self.note = note.into();
        self.system()
    }
    pub fn size(&self) -> u64 {
        self.bytes
    }
    /// Kendisi kalır, içinden seçilebilir.
    pub(crate) fn opens(&self) -> bool {
        self.system && self.opens
    }
    pub(crate) fn at(&self, path: &[usize]) -> Option<&Node> {
        path.iter().try_fold(self, |n, tag| n.children.iter().find(|c| c.tag == *tag))
    }
    /// Yolun ucundaki ya da üstündeki klasörlerden biri işaretli mi?
    pub(crate) fn covered(&self, path: &[usize]) -> bool {
        self.picked || path.split_first().is_some_and(|(tag, rest)| self.children.iter().find(|c| c.tag == *tag).is_some_and(|c| c.covered(rest)))
    }
    /// Yolun ucundakini işaretler ya da bırakır. İşaretli bir klasörün içinden biri bırakılınca
    /// klasörün işareti içindeki öbürlerine geçer.
    pub(crate) fn toggle(&mut self, path: &[usize]) {
        if self.covered(path) {
            self.release(path);
        } else if let Some(n) = path.iter().try_fold(self, |n, tag| n.children.iter_mut().find(|c| c.tag == *tag)) {
            if !n.system {
                n.clear();
                n.picked = true;
            }
        }
    }
    fn release(&mut self, path: &[usize]) {
        let whole = std::mem::take(&mut self.picked);
        let Some((tag, rest)) = path.split_first() else { return };
        for c in &mut self.children {
            c.picked |= whole && !c.system;
            if c.tag == *tag {
                c.release(rest);
            }
        }
    }
    fn clear(&mut self) {
        self.picked = false;
        self.children.iter_mut().for_each(Node::clear);
    }
    /// İşaretlilere bakar; işaretli klasörün içine ayrıca girmez. `see`, işaretliye giden yolu
    /// (kökten kendisine) alır.
    pub(crate) fn marked<'a>(&'a self, way: &mut Vec<&'a Node>, see: &mut impl FnMut(&[&'a Node])) {
        way.push(self);
        if self.picked {
            see(way);
        } else {
            self.children.iter().for_each(|c| c.marked(way, see));
        }
        way.pop();
    }
    /// Bu numaraların işaretini kaldırır.
    pub(crate) fn unmark(&mut self, tags: &HashSet<usize>) {
        self.picked &= !tags.contains(&self.tag);
        self.children.iter_mut().for_each(|c| c.unmark(tags));
    }
    /// Kaldırılabilenlerden bu numaralı olanları işaretler.
    pub(crate) fn mark(&mut self, tags: &HashSet<usize>) {
        self.picked = !self.system && tags.contains(&self.tag);
        self.children.iter_mut().for_each(|c| c.mark(tags));
    }
    pub(crate) fn remove(&mut self, tags: &HashSet<usize>) {
        let sum = |n: &Node| n.children.iter().map(|c| c.bytes).sum::<u64>();
        let before = sum(self);
        self.children.retain(|c| !tags.contains(&c.tag));
        self.children.iter_mut().for_each(|c| c.remove(tags));
        self.bytes -= before - sum(self);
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
    /// Bölüm daha yapılmadı: sayfa görünür, ama basılacak hiçbir şey sunmaz.
    pub soon: bool,
    /// Temizlikten önce sorulacak soru; `{}` yerine seçilen miktar yazılır.
    pub confirm: Option<[String; 2]>,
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
            soon: false,
            confirm: None,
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

    fn names(root: &Node) -> Vec<&str> {
        let mut out = Vec::new();
        root.marked(&mut Vec::new(), &mut |way| out.extend(way.last().map(|n| n.name.as_str())));
        out
    }

    #[test]
    fn marked_nodes_are_collected_and_removed() {
        let a = Node::folder("A", vec![Node::file("a1", 5).tag(2), Node::file("a2", 7).tag(3), Node::file("küçükler", 1).tag(4).note("toplam")]).tag(1);
        let locked = Node::folder("C", vec![Node::file("c1", 50).system().tag(7), Node::file("c2", 50).tag(8)]).system().tag(6);
        let mut root = Node::folder("Disk", vec![a, Node::file("b", 11).tag(5), locked]);
        assert_eq!(root.size(), 124);
        assert!(root.at(&[6]).is_some_and(Node::opens) && !root.at(&[1]).is_some_and(Node::opens));

        // Kilitli olan işaretlenmez, içindeki işaretlenir.
        root.toggle(&[6]);
        root.toggle(&[6, 7]);
        root.toggle(&[1, 4]);
        assert!(names(&root).is_empty());
        root.toggle(&[6, 8]);
        root.toggle(&[1, 3]);
        assert_eq!(names(&root), ["a2", "c2"]);
        // Klasör içindekilerin yerine geçer; içinden biri bırakılınca öbürleri işaretli kalır.
        root.toggle(&[1]);
        assert!(root.covered(&[1, 2]));
        assert_eq!(names(&root), ["A", "c2"]);
        root.toggle(&[1, 2]);
        assert_eq!(names(&root), ["a2", "c2"]);

        root.unmark(&HashSet::from([8]));
        assert_eq!(names(&root), ["a2"]);
        root.remove(&HashSet::from([3, 5]));
        assert_eq!((root.size(), root.at(&[1]).map(Node::size)), (106, Some(6)));
    }
}
