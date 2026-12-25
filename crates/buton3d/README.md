# buton3d

3D görünümlü butonlar ve hazır sayfalar. Resim dosyası yok, her şey Rust koduyla çizilir.

## Projene ekleme

1. `buton3d` klasörünü projenin içine, `Cargo.toml` dosyanın yanına kopyala.
2. Projenin `Cargo.toml` dosyasına ekle:

```toml
[dependencies]
buton3d = { path = "buton3d", features = ["egui"] }

# Geliştirirken de akıcı olsun
[profile.dev.package.buton3d]
opt-level = 3
```

egui kullanmıyorsan `features` kısmını yazma; paket o zaman hiçbir şeye bağlı değildir.

## egui / eframe ile

```rust
use buton3d::{widgets::*, Icon, Theme};

if ui.add(RoundButton::new(&Theme::VIOLET, "Tara")).clicked() { /* ... */ }

ui.add(RoundButton::new(&Theme::BLUE, "Durdur").diameter(140.0).progress(Some(0.4)));
ui.add(TileButton::new(&Theme::GREEN, Icon::Play, "Başlat"));
ui.add(SidebarButton::new(&Theme::ORANGE, "Performans", true));
ui.add(PillButton::new("Yükselt"));
ui.add(GlassButton::new(Icon::Bell, "Bildirimler"));
```

Yuvarlak butonun ışığı butonun çevresine taşar; etrafında çapının yaklaşık
0,8 katı boşluk bırak ya da `.glow(false)` yaz.

egui 0.29 ve 0.38 ile denendi. Projen eski bir egui kullanıyorsa ve
"`Widget` is not satisfied" hatası alırsan iki sürüm yan yana gelmiştir;
kendi sürümünü yazıp bir kez çalıştır:

```sh
cargo update -p egui@0.38.1 --precise 0.29.1
```

## Hazır sayfalar (egui)

Bir bölümün bütün ekranları tek bir `Flow` içindedir: giriş, tarama, sonuç,
inceleme listesi, temizlik, bitiş ve boş sonuç. Görünüm paketten, iş senden:

```rust
use buton3d::pages::{backdrop, Event, Flow, Group, Item, Section, Style};
use buton3d::{Icon, Theme};

// Bir kez kur, uygulamanın durumunda sakla.
let mut s = Section::new(Theme::GREEN, "Temizlik", "Gereksiz dosyaları temizle.");
s.features = vec![(Icon::Trash, "Sistem Çöpü".into())];
let mut flow = Flow::new(s);

// Her karede:
let area = ui.max_rect();
backdrop(ui, area, &flow.section.theme);
match flow.show(ui, area, &Style::default()) {
    Some(Event::ScanStarted)  => { /* taramayı ayrı iş parçacığında başlat */ }
    Some(Event::CleanStarted) => { /* flow.targets() içindekileri temizle */ }
    Some(Event::ScanStopped | Event::CleanStopped) => { /* işi durdur */ }
    _ => {}
}

// İş ilerledikçe ve bitince:
flow.progress = 0.4;
flow.scan_done(vec![Group::new(Icon::Trash, "Önbellek", "Silmek güvenlidir.", "Temizle",
    vec![Item::new("Uygulama önbelleği", "Önbellek", 1_860_000_000)])]);
flow.clean_done();
```

Paket hiçbir dosyaya dokunmaz; silme işini senin kodun yapar.

| Ne | Nasıl |
|---|---|
| Kartlı özet sayfası | `section.summary = true`, kartlar için `section.groups` baştan verilir |
| Disk haritası | `flow.map_done(Node::folder("Disk", vec![Node::file("a.zip", 5).tag(1), ...]))`; her öğenin numarası (`tag`) ayrı olmalı |
| Klasör seçici, ayar, hesap listesi | `section.control = Some(Control::...)` |
| Araçlar ızgarası | `Tools::new(...).show(ui, area, &style)` |
| Adım adım tanıtım | `Carousel::new(...).show(...)` |
| Etkinlik grafikleri | `Activity::new(...).show(...)` |
| Sol menü, uyarı, öneri listesi | `sidebar`, `dialog`, `popover` |
| Yazı tipleri ve başka dil | `Style { light, regular, medium, semibold, words }` |

Sayfalar 1200 × 720 puntoya göre çizilir; pencere büyürse içerik ortalanır,
küçülürse taşar. Pencerenin en küçük boyunu buna göre ayarla.
Vitrindeki ince yazılar için `src/main.rs` içindeki `fonts` ve `style`
fonksiyonlarını kopyala; yoksa egui'nin kendi yazı tipi kullanılır.
Çalışan tam örnek: vitrindeki `src/main.rs` ve `src/samples.rs`.

### Yuvarlak butonu pencereden taşırma (Mac)

Vitrindeki gibi yarısı içeride, yarısı dışarıda dursun istiyorsan:

1. Vitrindeki `src/overhang.rs` dosyasını projene kopyala, `main.rs` başına `mod overhang;` yaz.
2. Vitrinin `Cargo.toml` dosyasındaki `winit`, `objc2`, `objc2-foundation` ve
   `objc2-app-kit` satırlarını da kopyala.
3. Ana pencereyi `ViewportBuilder` üzerinde `.with_transparent(true)` ile aç;
   yoksa butonun çevresinde siyah bir kare görünür.
4. Her karede:

```rust
flow.button.place = self.overhang.place(frame);          // sayfadan önce
let event = flow.show(ui, area, &style);
let face = flow.button.face().cloned();                  // sayfadan sonra
if self.overhang.show(&ctx, frame, face.as_ref(), font) {
    flow.button.press();
    ctx.request_repaint();
}
```

Birden çok bölümün varsa bunu yalnızca ekranda olan için yap; butonsuz bir
sayfada `face` yerine `None` ver. Tam ekranda ve Mac dışındaki sistemlerde
buton kendiliğinden pencerenin içinde çizilir. Bu dosya eframe 0.38 ile yazıldı.

egui kullanmıyorsan büyük görseller ve zeminler yine resim olarak gelir:
`hero(&Theme::GREEN, 378.0, 2.0)`, `badge(...)`, `bubble(...)`, `backdrop(&Theme::GREEN, 300, 180, saniye)`; `saniye` arttıkça
zemindeki renkler özgün sayfadaki gibi yavaşça döner.

## Başka bir arayüzle (iced, slint, tauri, bevy, wgpu ...)

```rust
use buton3d::{round_button, Round, Theme};

let img = round_button(&Theme::VIOLET, &Round { hover: 1.0, ..Round::default() });
// img.width, img.height, img.rgba  (RGBA, düz alfa; gerekiyorsa img.premultiplied())
```

`round_with_glow`, `glow`, `tile`, `sidebar`, `pill`, `glass` ve `icon_only`
aynı biçimde çalışır. Yazıyı kendi arayüzünle üstüne koy. Hareket için:
`HOVER_SCALE`, `PRESS_SCALE`, `MOVE_SECONDS`, `ease`.

## Renkler

`VIOLET GREEN MAGENTA ORANGE BLUE TEAL INDIGO SKY PLUM`, hepsi `Theme::ALL` içinde.
Kendi rengin:

```rust
let benim = Theme::from_tint("Benim", Icon::Star, buton3d::hex(0xE0403A));
```
