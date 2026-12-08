# Tenon

Windows ve WSL'deki git repolarını aynı hızda, F5'e basmadan canlı yenileyen bir masaüstü git istemcisi. Rust ve GPUI ([gpui-kit](https://github.com/longbridge/gpui-kit)) ile yazılacak.

İsim: *tenon* (zıvana dili), iki ahşap parçayı birbirine kilitleyen çıkıntı. Burada Windows ile WSL'yi birleştiren parçayı anlatıyor.

## Çıkış noktası: neden?

Kullanıcı şu an Windows'ta başka bir git istemcisi kullanıyor. En büyük şikâyeti şu: Windows'taki repolarda değişiklikler kendiliğinden yansıyor, ama WSL'deki repolarda F5'e basmak ya da pencereden çıkıp geri gelmek gerekiyor. Ayrıca WSL repolarında genel bir yavaşlık var.

### WSL sorununun asıl sebebi

other clients, WSL'deki repoya `\\wsl.localhost\...` yolu, yani 9P protokolü üzerinden erişiyor:
1. Windows'un dosya değişikliği API'si (`ReadDirectoryChangesW`) 9P üzerinde Linux tarafındaki değişiklikleri iletmiyor. Bu yüzden F5 gerekiyor.
2. 9P'de her dosya erişimi pahalı, dolayısıyla `git status` gibi işlemler yavaş.

Windows tarafında ne kadar hızlı kod yazılırsa yazılsın, Windows'tan WSL dosyalarını okumaya devam ettiği sürece bu iki sorun çözülmez. Çözüm mimaride.

## Mimari kararı

Model, VS Code Remote-WSL ve Zed'in uzaktan geliştirme özelliğiyle aynı: **arayüz Windows'ta, ajan WSL'nin içinde.**

```
Windows: tenon (GPUI arayüzü)  ◄── stdio pipe ──►  WSL: tenon-agent (Linux binary)
  - Windows repoları: çekirdek kendi           - inotify (notify crate) ile anlık değişiklik bildirimi
    sürecinde, ReadDirectoryChangesW ile        - gix ile status/log/diff, doğrudan ext4 üzerinde
  - WSL repoları: ajan üzerinden               - yazma işlemleri: Linux'taki git CLI
```

- **Taşıma:** Arayüz ajanı `wsl.exe -d <distro> -- tenon-agent` ile başlatır ve onunla stdin/stdout üzerinden konuşur. Port, firewall veya kimlik doğrulama gerekmez. Mesajlar length-prefixed postcard/bincode ya da JSON-RPC olabilir.
- **Ortak çekirdek:** Git mantığı tek bir yerde. Windows repoları için arayüz çekirdeği doğrudan çağırır, WSL repoları için ajan üzerinden; ikisi aynı trait arkasında durur.
- **Ajanın kurulumu:** Arayüz, ajanın Linux binary'sini içinde taşır. İlk bağlantıda `~/.local/share/tenon/` altına kopyalar, sürüm değişirse günceller.
- **Git:** Okuma için gix (gitoxide), yazma işlemleri için (commit, rebase, merge, push) git CLI. Böylece WSL'deki git ayarları, SSH anahtarları, hook'lar ve credential helper olduğu gibi kullanılır.
- **Dikkat edilecekler:** inotify'ın izleyebileceği dosya sayısı sınırlı (`fs.inotify.max_user_watches`); `.git` klasörünü ve ignore edilen dosyaları akıllıca filtrelemek gerekiyor.

## gpui-kit notları

Repo: https://github.com/longbridge/gpui-kit (Apache-2.0). Windows, macOS ve Linux'u destekliyor. Bu proje için işe yarayanlar: virtual scroll yapan tablolar ve listeler (commit listesi), Tree-sitter ile renklendiren bir kod editörü (diff ve merge editörü), sürüklenip kaydedilebilen dock paneller, markdown render'ı.

Riskler: GPUI'nin API'si hâlâ hızlı değişiyor. Commit graph hazır bir bileşen olarak yok; şerit yerleşimini kendimiz hesaplayıp canvas/paint ile çizeceğiz.

## Planlanan yapı (henüz kurulmadı)

Cargo workspace:
- `tenon-core`: gix ile git okuma ve değişiklikleri tek tip olaylara dönüştürme
- `tenon-agent`: WSL ajanı; inotify ile izleme ve stdout üzerinden olay akışı
- `tenon`: Windows'taki gpui-kit arayüzü

## Yol haritası

1. **Prototip:** Ajan bir WSL reposunu izleyip değişen status'u akıtır, Windows'taki minimal gpui-kit penceresi değişiklik listesini canlı gösterir. Ölçülecek şey: WSL'de bir dosya kaydedildiğinde pencerenin kaç milisaniyede güncellendiği.
2. **MVP** (tahmini 2–3 ay, akşam ve hafta sonu çalışarak): repo sekmeleri, commit graph, staging ve hunk staging, commit, diff, branch ve checkout, fetch/pull/push.
3. Sonrası: interactive rebase, merge çakışması editörü, blame, stash, submodule. diğer istemcinin tüm özelliklerine ulaşmak hedef değil; önce kullanıcının günlük akışındaki eksikler kapatılacak.

## Bu arada geçici çözümler

Zed (Windows sürümü WSL klasörlerini ajan modeliyle açıyor), VS Code Remote-WSL ile GitLens, ya da WSL içinde lazygit veya gitui.

## Durum

- 2026-12-09: Repo oluşturuldu, varsayılan branch `master`. GitHub'da private repo: `denizguzel/tenon`. Sıradaki adım: workspace iskeletini ve prototipi kurmak.
