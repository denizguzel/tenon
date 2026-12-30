# Tenon user interface strings: Turkish.
#
# Must define exactly the messages of en-US/tenon.ftl with the same variables.
# Keep variables free of suffixes: write "Dal: { $branch }", not "{ $branch } dalında".

app-name = Tenon
app-name-dev = Tenon Dev
dev-badge = dev
dev-badge-revision = dev · { $branch } · { $commit }
dev-info-title = Geliştirme sürümü
dev-info-revision = Dal: { $branch }, commit: { $commit }
dev-info-dirty = Commit edilmemiş değişikliklerle derlendi (*)
dev-info-built = Derleme: { $age }
dev-info-settings = Ayarlar: { $path }
dev-info-agent = WSL ajanı: { $path }
dev-info-agent-embedded = WSL ajanı: gömülü
dev-info-driver = Sürücü: { $transport }
dev-info-driver-off = Sürücü: kapalı
dev-menu-open-settings = Ayar klasörünü aç
dev-menu-open-logs = Log klasörünü aç
dev-menu-copy-info = Derleme bilgisini kopyala
dev-menu-restart = Yeniden başlat

## Where HEAD points

head-branch = Dal: { $branch }
head-unborn = Dal: { $branch } (henüz commit yok)
head-detached = Ayrık HEAD: { $commit }

## Working tree status

status-clean = Commit edilecek değişiklik yok, çalışma dizini temiz
status-summary = { $count ->
    [one] { $count } dosya değişti
   *[other] { $count } dosya değişti
}
status-staged = Hazırlanan
status-unstaged = Hazırlanmayan
status-line = { $change }: { $path }

## Kinds of file changes

change-added = Eklendi
change-modified = Değiştirildi
change-deleted = Silindi
change-renamed = Yeniden adlandırıldı (eski adı: { $from })
change-copied = Kopyalandı (kaynak: { $from })
change-type-changed = Türü değişti
change-untracked = İzlenmiyor
change-conflict-both-modified = Çakışma: iki tarafta da değişti
change-conflict-both-added = Çakışma: iki tarafta da eklendi
change-conflict-both-deleted = Çakışma: iki tarafta da silindi
change-conflict-added-by-us = Çakışma: bizde eklendi
change-conflict-added-by-them = Çakışma: onlarda eklendi
change-conflict-deleted-by-us = Çakışma: bizde silindi
change-conflict-deleted-by-them = Çakışma: onlarda silindi
change-intent-to-add = Eklenecek olarak işaretli

## Errors and warnings

error-path-not-found = Bu klasör yok: { $path }
error-not-a-repository = Bir git reposunun içinde değil: { $path }
error-bare-repository = Bu bir bare repo, çalışma dizini yok: { $path }
error-unknown-repo = Bu repo artık açık değil.
error-watch-limit = Sistemin dosya izleme sınırına ({ $limit }) ulaşıldı, bu yüzden bazı değişiklikler kendiliğinden görünmeyebilir. Düzeltmek için fs.inotify.max_user_watches değerini artırın.
error-watch-limit-unknown = Sistemin dosya izleme sınırına ulaşıldı, bu yüzden bazı değişiklikler kendiliğinden görünmeyebilir.
error-watch-unavailable = Bu repodaki değişiklikler izlenemiyor, bu yüzden kendiliğinden görünmeyecek.
error-agent-start-failed = Tenon ajanı şu WSL dağıtımında başlatılamadı: { $distro }
error-protocol-mismatch = WSL ajanı { $theirs } numaralı protokol sürümünü kullanıyor, Tenon'un bu sürümü ise { $ours } numaralı sürümü bekliyor. Ajanı güncellemek için Tenon'u yeniden başlatın.
error-agent-disconnected = WSL ajanıyla bağlantı koptu.
error-git-failed = git { $command } başarısız oldu:
    { $message }
error-git-not-found = git bulunamadı. git'i kurun (Windows diskindeki depolar için Git for Windows) ya da Tercihler > Git'ten git programını seçin.
error-git-not-found-macos = git bulunamadı. git'i kurun (Xcode Command Line Tools ya da Homebrew) ya da Tercihler > Git'ten git programını seçin.
error-git-not-found-linux = git bulunamadı. git'i dağıtımınızın paket yöneticisiyle kurun ya da Tercihler > Git'ten git programını seçin.
error-cancelled = İptal edildi.
error-not-found = Bulunamadı: { $what }
error-internal = Bir şeyler ters gitti.
status-problem-title = Bu repoda bir sorun var
status-problem-details = Ayrıntıları göster
error-details = Ayrıntılar: { $detail }

## Window

open-button = Aç
failure-missing-title = Klasör bulunamadı
failure-missing-body = Tenon bu klasörü bulamıyor. Taşınmış, yeniden adlandırılmış ya da silinmiş olabilir.
failure-not-repo-title = Git reposu değil
failure-not-repo-body = Bu klasör bir git reposunun içinde değil. Dosyalarını izlemeye başlamak için burada bir repo oluşturabilirsin.
failure-bare-title = Bare repo
failure-bare-body = Bu reponun çalışma dizini yok; gösterilecek dosya yok.
failure-title = Bu repo açılamadı
failure-init = Burada repo oluştur
failure-retry = Yeniden dene
failure-forget = Son açılanlardan kaldır
failure-close = Sekmeyi kapat
failure-show-details = Ayrıntıları göster
failure-hide-details = Ayrıntıları gizle
failure-copy-details = Ayrıntıları kopyala
open-in-progress = Repo açılıyor…

## Window and tabs

operation-failed = İşlem başarısız oldu
git-failed-title = git { $command } başarısız oldu
files-and-more = { $files } ve { $count } tane daha
git-failure-local-changes-title = Yerel değişiklikler engel oluyor
git-failure-local-changes = Commit edilmemiş değişikliklerinizin üzerine yazılacaktı. Önce commit edin ya da stash'e alın, sonra tekrar deneyin.
git-failure-local-changes-files = Şu dosyalardaki commit edilmemiş değişikliklerinizin üzerine yazılacaktı: { $files }. Önce commit edin ya da stash'e alın, sonra tekrar deneyin.
git-failure-untracked-title = İzlenmeyen dosyalar engel oluyor
git-failure-untracked = İzlenmeyen dosyaların üzerine yazılacaktı. Önce taşıyın, silin ya da commit edin, sonra tekrar deneyin.
git-failure-untracked-files = Şu izlenmeyen dosyaların üzerine yazılacaktı: { $files }. Önce taşıyın, silin ya da commit edin, sonra tekrar deneyin.
git-failure-conflicts-title = Çözülmesi gereken çakışmalar
git-failure-conflicts = Bazı değişiklikler çakışıyor. Çakışmaları Yerel Değişiklikler ekranında çözün, sonra devam edin ya da iptal edin.
git-failure-conflicts-files = { $count ->
    [one] Çakışan dosya: { $files }.
   *[other] { $count } dosyada çakışma var: { $files }.
} Bunları Yerel Değişiklikler ekranında çözün, sonra devam edin ya da iptal edin.
git-failure-unresolved-title = Çözülmemiş çakışmalar
git-failure-unresolved = Bazı çakışmalar henüz çözülmedi. Önce Yerel Değişiklikler ekranında çözün ya da iptal edin.
git-failure-in-progress-title = Süren başka bir işlem var
git-failure-in-progress = Bir merge, rebase, cherry-pick ya da revert henüz bitmedi. Önce devam ettirin ya da iptal edin.
git-failure-nothing-to-commit-title = Commit edilecek bir şey yok
git-failure-nothing-to-commit = Stage edilmiş değişiklik yok. Önce commit edilecek değişiklikleri stage edin.
git-failure-rejected-title = Push reddedildi
git-failure-rejected = Uzak branch'te bu branch'te olmayan commitler var. Önce pull yapın, sonra tekrar push edin.
git-failure-remote-moved-title = Force push durduruldu
git-failure-remote-moved = Uzak branch son fetch'inizden bu yana değişmiş, bu yüzden hiçbir şeyin üzerine yazılmadı. Yeni commitlerini görmek için fetch yapın.
git-failure-diverged-title = Branch'ler ayrıştı
git-failure-diverged = Hem bu branch'te hem de uzak branch'inde yeni commitler var. Birleştirmek için merge ya da rebase ile pull yapın.
git-failure-no-upstream-title = Upstream branch yok
git-failure-no-upstream = Bu branch bir uzak branch'i takip etmiyor. Upstream ayarlayarak push edin ya da branch'in menüsünden bir upstream seçin.
git-failure-authentication-title = Kimlik doğrulama başarısız
git-failure-authentication = Sunucu kullanıcı adınızı, parolanızı, token'ınızı ya da SSH anahtarınızı kabul etmedi.
git-failure-remote-not-found-title = Repo bulunamadı
git-failure-remote-not-found = Uzak repo yok ya da hesabınızın ona erişimi yok.
git-failure-network-title = Sunucuya ulaşılamıyor
git-failure-network = Ağ bağlantınızı ve uzak reponun adresini kontrol edip tekrar deneyin.
git-failure-exists-title = Bu ad kullanılıyor
git-failure-exists = Bu ad zaten var: { $name }. Başka bir ad seçin.
git-failure-not-merged-title = Branch birleştirilmemiş
git-failure-not-merged = Şu branch'te başka hiçbir branch'te olmayan commitler var: { $branch }. Bunları korumak istiyorsanız önce birleştirin.
git-failure-merge-commit-title = Merge commit
git-failure-merge-commit = Bu bir merge commit; karşılaştırılacak parent'ın seçilmesi gerekiyor. Tenon merge commitleri henüz revert ya da cherry-pick edemiyor.
git-failure-locked-title = Repo meşgul
git-failure-locked = Bu repoda başka bir git işlemi çalışıyor. Bitmesini bekleyin; çalışan yoksa .git/index.lock dosyasını silin.
bisect-run-not-ready-title = Bisect henüz çalıştırılamıyor
bisect-run-not-ready = Önce iyi ve kötü birer commit işaretleyin; komut oradan devam eder.
bisect-run-skipped-title = Bisect karar veremedi
bisect-run-skipped = { $count ->
    [one] Yalnızca atlanan commit'ler kaldı. İlk kötü commit kalan commit.
   *[other] Yalnızca atlanan commit'ler kaldı. İlk kötü commit, { $count } commit'ten biri.
}
bisect-run-failed-title = Komut bisect'i durdurdu
bisect-run-failed = Komut { $code } koduyla çıktı; bu kod iyi, kötü ya da atla anlamına gelmediği için çalıştırma durdu. Komutun repoda çalıştığını denetleyin; bisect sürüyor.
dialog-cancel = Vazgeç
dialog-will-run = Çalıştırılacak komut
dialog-copy-command = Komutu kopyala
open-dialog-title = Repo aç
open-dialog-description = Windows'ta (C:\src\proje) ya da WSL'de (\\wsl.localhost\Ubuntu\home\ben\proje) bir klasör.
open-dialog-description-macos = Bu Mac üzerinde bir klasör (~/src/proje).
open-dialog-description-linux = Bu bilgisayarda bir klasör (~/src/proje).
tab-new-tooltip = Başlangıç sayfası (Ctrl+T)
tab-new-tooltip-macos = Başlangıç sayfası (⌘T)
tab-all-tooltip = Tüm sekmeler
tab-menu-copy-path = Repo yolunu kopyala
tab-menu-copy-linux-path = Linux yolunu kopyala
tab-menu-open-web = Tarayıcıda aç
tab-menu-close = Sekmeyi kapat
tab-menu-close-others = Diğer sekmeleri kapat
tab-menu-close-right = Sağdaki sekmeleri kapat
tab-group-collapse = Grubu daralt
tab-group-expand = Grubu genişlet
tab-group-compact = Sekmeleri küçült
tab-group-show-titles = Sekme adlarını göster
tab-group-rename = Grubu yeniden adlandır…
tab-group-rename-title = Grubu yeniden adlandır
tab-group-rename-description = Gruptaki tüm repolar yeni ada taşınır.
tab-group-rename-ok = Yeniden adlandır
tab-group-ungroup = Grubu dağıt
tab-group-close = Grubu kapat
welcome-title = Açık repo yok
welcome-description = Başlamak için Windows'ta ya da WSL'de bir repo açın.
welcome-description-macos = Başlamak için bu Mac üzerinde bir repo açın.
welcome-description-linux = Başlamak için bu bilgisayarda bir repo açın.
welcome-recent = Son açılanlar
theme-menu = Tema
theme-light = Açık
theme-dark = Koyu
theme-system = Sistem
location-windows = Windows
location-windows-macos = macOS
location-windows-linux = Linux
status-live = Canlı
status-live-tooltip = Değişiklikler yenilemeye gerek kalmadan anında görünür. Biri geldiğinde nokta yanar.
location-wsl = WSL: { $distro }
status-fetched = Son fetch: { $age }
status-repositories = { $count ->
    [one] Son açılanlarda ve kaynak klasörlerde bir repo var
   *[other] Son açılanlarda ve kaynak klasörlerde { $count } repo var
}

## Menu bar

menu-file = Dosya
menu-init = Yeni repo oluştur…
menu-clone = Clone…
menu-open = Repo aç…
menu-start-page = Başlangıç sayfası
menu-palette = Komut paleti…
menu-close-tab = Sekmeyi kapat
menu-reopen-tab = Kapatılan sekmeyi geri aç
menu-check-updates = Güncellemeleri denetle…
menu-preferences = Tercihler…
menu-exit = Çıkış
menu-view = Görünüm
menu-local-changes = Yerel Değişiklikleri göster
menu-all-commits = Tüm Commit'leri göster
menu-references = Referansları göster
menu-zoom = Yakınlaştırma
menu-zoom-in = Yakınlaştır
menu-zoom-out = Uzaklaştır
menu-zoom-reset = Gerçek boyut
menu-repository = Repo
menu-fetch = Fetch
menu-pull = Pull
menu-pull-options = Seçeneklerle pull…
menu-push-options = Seçeneklerle push…
menu-push = Push
menu-stash = Değişiklikleri stash'le
menu-stash-message = Mesajla stash'le…
menu-bar-new-branch = Yeni branch…
menu-lfs = Git LFS
menu-lfs-fetch = Fetch
menu-lfs-pull = Pull
menu-lfs-push = Push
menu-lfs-prune = Eski nesneleri temizle
menu-lfs-install = Bu repoya kur
menu-apply-patch = Patch uygula…
menu-open-explorer = Dosya Gezgini'nde aç
menu-open-explorer-macos = Finder'da aç
menu-open-explorer-linux = Dosya yöneticisinde aç
menu-open-console = Konsolda aç
menu-repo-settings = Bu reponun ayarları…
menu-window = Pencere
menu-next-tab = Sonraki sekme
menu-previous-tab = Önceki sekme
menu-help = Yardım
menu-shortcuts = Klavye kısayolları
menu-about = Tenon Hakkında
# macOS menü çubuğu
menu-mac-services = Servisler
menu-mac-hide = Tenon'u Gizle
menu-mac-hide-others = Diğerlerini Gizle
menu-mac-show-all = Tümünü Göster
menu-mac-quit = Tenon'dan Çık
menu-mac-minimize = Küçült
menu-log-folder = Günlük klasörünü aç
about-version = Sürüm { $version }
about-development = { $version } (geliştirme sürümü)
about-description = Size yetişen git istemcisi: her değişiklik yapıldığı anda görünür, WSL'deki repolarda da.
about-description-macos = Size yetişen git istemcisi: her değişiklik yapıldığı anda görünür.
about-description-linux = Size yetişen git istemcisi: her değişiklik yapıldığı anda görünür.
about-built-with = Rust ile, GPUI ve gpui-kit kullanılarak yazıldı.
about-license = MIT Lisansı ile lisanslanmıştır.
about-licenses = Açık kaynak lisansları
licenses-title = Açık kaynak lisansları
licenses-hint = Tenon'un ve üzerine kurulduğu yazılımların lisansları. Okumak için bir öğeye tıklayın.
licenses-search = Ada göre ara

## Toolbar

toolbar-fetch = Fetch
toolbar-pull = Pull
toolbar-push = Push
toolbar-cancel-tooltip = İptal etmek için tıklayın
header-fetch = Fetch
header-pull = Pull
header-push = Push
header-publish = Yayınla
header-publish-tooltip = Bu dalı { $remote } deposuna gönder ve oradan takip et
head-detached-short = Ayrık HEAD: { $commit }
progress-fetching = Fetch yapılıyor…
progress-pulling = Pull yapılıyor…
progress-pushing = Push yapılıyor…
# e.g. "Fetching… 45%"
progress-percent = { $action } %{ $percent }
# An action or git's phase with the bytes moved, e.g. "Pushing… 45% · 35.9 MB / ~76.3 MB"
progress-transfer = { $action } · { $transfer }
# Bytes moved, of about how many, and per second; sizes come with their unit.
transfer-total-speed = { $done } / ~{ $total } · { $speed }/sn
transfer-total = { $done } / ~{ $total }
transfer-speed = { $done } · { $speed }/sn

## Running tasks: the title bar's pill and its list

# The title bar's pill while work runs, e.g. "2 tasks · 34%".
tasks-pill = { $count ->
    [one] 1 görev
   *[other] { $count } görev
}
tasks-pill-percent = { $count ->
    [one] 1 görev · %{ $percent }
   *[other] { $count } görev · %{ $percent }
}
# The pill while one task runs, e.g. "Pushing · 34%".
tasks-pill-single = { $task } · %{ $percent }
# The pill once the last task ended while its list was open.
tasks-none = Görev yok
tasks-tooltip = Süren görevler
tasks-title = Süren görevler
tasks-empty = Şu an çalışan bir şey yok.
tasks-percent = %{ $percent }
tasks-cancel = İptal et
tasks-fetching = Fetch yapılıyor
tasks-pulling = Pull yapılıyor
tasks-pushing = Push yapılıyor
tasks-cloning = Clone'lanıyor
tasks-bisect = git bisect çalışıyor
tasks-reading-history = Geçmiş okunuyor
tasks-searching-history = Geçmişte aranıyor
tasks-commit-graph = Geçmiş hızlandırılıyor
tasks-commit-graph-detail = commit-graph yazılıyor; bitene kadar büyük repoların geçmişi yavaş yüklenir

## Sidebar

sidebar-filter-placeholder = Dalları ve etiketleri filtrele
sidebar-local-changes = Yerel Değişiklikler
sidebar-all-commits = Tüm Commit'ler
sidebar-branches = Branch'ler
sidebar-remotes = Remote'lar
sidebar-tags = Tag'ler
sidebar-local-only = Hiçbir remote'ta yok: henüz push edilmemiş ya da orada silinmiş
sidebar-stashes = Stash'ler
sidebar-tree-label = Branch'ler, remote'lar ve tag'ler

## Several refs picked in the sidebar
sidebar-picked = { $count ->
    [one] 1 seçili
   *[other] { $count } seçili
}
sidebar-picked-actions = Seçili ref'ler için eylemler
sidebar-picked-clear = Seçimi temizle
sidebar-none-merged = Mevcut branch'e merge edilmiş branch yok.
sidebar-none-gone = Upstream'i silinmiş branch yok.
menu-select-merged = Merge edilmiş branch'leri seç
menu-select-gone = Upstream'i silinmiş branch'leri seç
bulk-push-branches = { $count ->
    [one] 1 branch'i push et
   *[other] { $count } branch'i push et
}
bulk-fast-forward = { $count ->
    [one] 1 branch'i upstream'ine fast-forward et
   *[other] { $count } branch'i upstream'lerine fast-forward et
}
bulk-local-branches = { $count ->
    [one] 1 local branch oluştur
   *[other] { $count } local branch oluştur
}
bulk-push-tags = { $count ->
    [one] 1 tag'i şuraya push et: { $remote }
   *[other] { $count } tag'i şuraya push et: { $remote }
}
bulk-compare = Karşılaştır: { $from } → { $to }
bulk-show-only = History'de yalnızca bunları göster
bulk-hide = History'de gizle
bulk-pin = { $count ->
    [one] 1 branch'i sabitle
   *[other] { $count } branch'i sabitle
}
bulk-unpin = { $count ->
    [one] 1 branch'in sabitlemesini kaldır
   *[other] { $count } branch'in sabitlemesini kaldır
}
bulk-copy-names = Adları kopyala
bulk-delete = { $count ->
    [one] 1 ref'i sil…
   *[other] { $count } ref'i sil…
}
bulk-delete-tags-remote = Sil, tag'leri şurada da sil: { $remote }…
bulk-delete-title = { $count ->
    [one] 1 ref'i sil
   *[other] { $count } ref'i sil
}
bulk-delete-description = Local branch'ler merge edilmemiş olsalar da silinir. Bir remote'ta silinen herkes için gider.
bulk-delete-list = Silinecekler
bulk-delete-unmerged = Mevcut branch'e merge edilmemiş, commit'leri kaybolabilir: { $names }
bulk-delete-head = { $name } checkout edilmiş olduğu için kalıyor.
bulk-delete-ok = Sil
bulk-deleted = { $count ->
    [one] 1 ref silindi
   *[other] { $count } ref silindi
}
bulk-item-branch = Branch { $name }
bulk-item-remote-branch = Remote branch { $name }
bulk-item-tag = Tag { $name }
state-merging = Bir merge sürüyor.
state-rebasing = Bir rebase sürüyor.
state-cherry-picking = Bir cherry-pick sürüyor.
state-reverting = Bir revert sürüyor.
state-bisecting = Bir bisect sürüyor.
state-applying-patches = Yamalar uygulanıyor.
state-continue = Devam et
state-abort = İptal et

## Branch, tag and stash actions

menu-checkout = Checkout
menu-merge-into-head = '{ $name }' branch'ini '{ $head }' branch'ine merge et…
menu-rebase-onto = '{ $head }' branch'ini '{ $name }' üzerine rebase et
menu-delete = Sil…
menu-branch-pull = Pull…
menu-branch-force-push = Force push et: '{ $remote }'
menu-branch-push = Push et: '{ $remote }'
menu-branch-pull-request = Pull request oluştur
branch-mark-pinned = Listenin en üstüne sabitle
branch-mark-filtered = Filtrele: Tüm Commit'ler yalnızca filtrelenen dalları gösterir
branch-mark-hidden = Tüm Commit'lerde gizle
menu-interactive-rebase-onto = '{ $head }' branch'ini '{ $name }' üzerine interactive rebase et…
menu-rename = Yeniden adlandır…
menu-push-tag = Push et, remote: '{ $remote }'
menu-stash-apply = Uygula
menu-stash-pop = Uygula ve sil
menu-stash-drop = Sil
branch-new-title = Yeni branch
branch-new-hint = Klasör oluşturmak için ayraç olarak '/' kullanın.
branch-new-name = Ad
branch-new-start = Başlangıç
branch-new-checkout = Yeni branch'e checkout yap
branch-new-create = Branch oluştur
branch-new-exists = Bu adda bir branch zaten var.
branch-rename-title = Branch'i yeniden adlandır
branch-rename-ok = Yeniden adlandır
branch-delete-title = Branch'i sil
branch-delete-description = Bu branch silinsin mi: { $name }? Başka hiçbir branch'te olmayan commit'ler kaybolabilir.
branch-delete-remote-description = Bu branch remote repodan silinsin mi: { $name }?
branch-delete-ok = Sil
branch-deleted = { $name } silindi
toast-undo = Geri al
toast-pull = Pull
toast-stash-and-switch = Stash'le ve geç
stash-title = Değişiklikleri stash'le
stash-ok = Stash'le

## The command palette and preferences

palette-placeholder = Repo ya da yol aç, komut çalıştır…
palette-repositories = Repolar
palette-commands = Komutlar
preferences-title = Tercihler
preferences-tooltip = Tercihler (Ctrl+,)
preferences-tooltip-macos = Tercihler (⌘,)
preferences-theme = Tema
preferences-language = Dil
preferences-language-system = Sistem
preferences-language-restart = Tenon yeniden başlatılınca geçerli olur.
preferences-folders = Kaynak klasörler
preferences-folders-empty = Henüz klasör yok.
preferences-folders-remove = Listeden kaldır
preferences-folders-add = Klasör ekle…
preferences-folders-description = Bu klasörlerdeki repolar komut paletinde (Ctrl+K) listelenir.
preferences-folders-description-macos = Bu klasörlerdeki repolar komut paletinde (⌘K) listelenir.
update-check = Güncellemeleri denetle
update-none = Tenon güncel.
update-package-managed = Tenon paket yöneticisiyle kurulmuş; güncellemeleri sistem güncellemeleriyle gelir.
update-failed = Güncellemeler denetlenemedi. Ayrıntılar günlükte.
update-badge = Güncelle
update-badge-tooltip = Tenon { $version } çıktı
update-installing = Güncelleniyor…
update-title = Tenon { $version } çıktı
update-current = Kullandığınız sürüm: { $current }. Tenon güncellemeyi siz çalışırken indirir, doğrular ve kurar; uygun olduğunda yeniden başlatın. Açık sekmeler geri gelir.
update-no-file = Bu sürümde bu bilgisayar için bir indirme yok. Sürüm sayfasından edinin.
update-later = Sonra
update-install = Güncelle
update-open-page = Sürüm sayfası
update-install-failed = Güncelleme kurulamadı. Ayrıntılar günlükte.
update-ready = Yeniden başlat ve güncelle
update-ready-tooltip = Tenon { $version } kuruldu. Yeniden başlatmak için tıklayın; açık sekmeler geri gelir.
update-ready-toast = Güncelleme kuruldu. Uygun olduğunda sağ üstteki "Yeniden başlat ve güncelle" düğmesine tıklayın.
update-restart-failed = Tenon yeniden başlatılamadı. Güncellemeyi kullanmak için kapatıp yeniden açın.
preferences-fetch = Otomatik fetch
preferences-fetch-off = Kapalı
preferences-fetch-minutes = { $minutes ->
    [one] Her dakika
   *[other] { $minutes } dakikada bir
}
preferences-tab-general = Genel
preferences-tab-appearance = Görünüm
preferences-tab-git = Git
preferences-change-signs = + ve − işaretleri
preferences-change-signs-description = Eklenen ve silinen satırların başında, renklere ek olarak gösterilir.
preferences-avatars = Avatarlar
preferences-gravatar = Resimleri Gravatar'dan yükle
preferences-gravatar-description = Yazarın e-postasının hash'i gönderilir. GitHub'ın gizli adresleri için resim GitHub'dan gelir.
preferences-avatar-style = Varsayılan avatar
preferences-avatar-style-description = Gravatar kapalıysa veya görsel yoksa kullanılır. Baş harfler dışındakiler, e-posta adresinin özetiyle DiceBear'dan indirilir.
avatar-style-initials = Baş harfler (indirme yok)
avatar-style-glass = Cam
avatar-style-shapes = Şekiller
avatar-style-rings = Halkalar
avatar-style-identicon = Identicon
avatar-style-thumbs = Başparmaklar
avatar-style-notionists = Notionists
avatar-style-lorelei = Lorelei
avatar-style-bottts = Robotlar
avatar-style-fun-emoji = Emoji
preferences-sidebar-counts = Kenar çubuğu sayıları
preferences-commit-order = Commit sırası
preferences-git-program = Git programı
preferences-git-program-description = Windows diskindeki repolar için kullanılır. Boşsa PATH'teki git ya da Git for Windows'un klasöründeki git bulunur. WSL'deki repolar WSL'in kendi git'ini kullanır.
preferences-git-program-description-macos = Boşsa PATH'teki git bulunur (Homebrew ya da Xcode Command Line Tools).
preferences-git-program-description-linux = Boşsa PATH'teki git bulunur.
preferences-git-program-placeholder = Otomatik bul
preferences-git-program-browse = Gözat…
preferences-git-program-pick = git.exe seçin
git-status-checking = git aranıyor…
git-status-path = PATH'teki Git { $version }.
git-status-at = Git { $version }: { $program }
git-status-old = Git { $version } çok eski. Tenon için en az { $min } gerekli.
git-status-broken = Bu program git olarak çalışmıyor: { $program }
git-status-missing = git bulunamadı.
git-missing-title = Git kurulu değil
git-missing-body = Windows diskindeki depolar için Git for Windows gerekli. WSL'deki depolar WSL'nin kendi git'ini kullanır ve onsuz da çalışır.
git-missing-body-macos = git'i Xcode Command Line Tools (xcode-select --install) ya da Homebrew (brew install git) ile kurun.
git-missing-body-linux = git'i dağıtımınızın paket yöneticisiyle kurun (örneğin: sudo apt install git).
git-old-title = Git { $version } çok eski
git-old-body = Windows diskindeki depolar için en az Git { $min } gerekli.
git-old-body-macos = Tenon için en az Git { $min } gerekli.
git-old-body-linux = Tenon için en az Git { $min } gerekli.
git-broken-title = Tercihler'deki git programı çalışmıyor
git-broken-body = Tenon şu programı çalıştıramadı: { $program }. Başka birini seçin ya da git'in otomatik bulunması için ayarı boş bırakın.
git-install-winget = winget ile kur
git-update-winget = winget ile güncelle
git-download = Git'i indir
git-set-path = git'i seç…
git-check-again = Yeniden dene
git-not-now = Şimdi değil
git-winget-started = winget kendi penceresinde çalışıyor. Pencere kapanınca Tenon git'i yeniden arar.
git-winget-failed = winget başlatılamadı. Git'i git-scm.com adresinden indirin.
preferences-pull-mode = Pull yöntemi
preferences-pull-merge = Merge
preferences-pull-rebase = Rebase
preferences-pull-autostash = Pull'dan önce stash'le
preferences-pull-autostash-description = Commit edilmemiş değişiklikleri kenara alır, pull'dan sonra geri uygular.
preferences-order-date = Tarihe göre
preferences-order-topological = Topolojik
preferences-commit-order-description = Topolojik sıralama, bir branch'in commit'lerini bir arada tutar.
preferences-windows = Windows
preferences-windows-macos = macOS
preferences-windows-linux = Linux
preferences-identity = Kimlik
preferences-identity-description = Kendi kimliği tanımlı olmayan repolardaki commit'lerde kullanılır (user.name ve user.email). Windows'un ve her WSL dağıtımının kendi kimliği vardır.
preferences-identity-description-macos = Kendi kimliği tanımlı olmayan repolardaki commit'lerde kullanılır (user.name ve user.email).
preferences-identity-description-linux = Kendi kimliği tanımlı olmayan repolardaki commit'lerde kullanılır (user.name ve user.email).
preferences-identity-failed = Git kimliği kaydedilemedi
avatar-shuffle = Başka avatar
avatar-shuffle-tooltip = Başka bir avatar için tıklayın
avatar-reset = İlk avatara dön

## Local Changes

changes-unstaged = Stage'lenmemiş
changes-staged = Stage'lenmiş
changes-stage-all = Tümünü stage'le
changes-unstage-all = Tümünü stage'den çıkar
changes-stage-selected = { $count ->
    [one] Stage'le
   *[other] { $count } dosyayı stage'le
}
changes-unstage-selected = { $count ->
    [one] Stage'den çıkar
   *[other] { $count } dosyayı stage'den çıkar
}
changes-stage-tooltip = Stage'le (Enter)
changes-unstage-tooltip = Stage'den çıkar (Enter)
changes-menu-stage = Stage'le
changes-menu-unstage = Stage'den çıkar
changes-menu-discard = Değişiklikleri at…
changes-menu-copy-path = Yolu kopyala
file-header-copy-path = Yolu kopyala
changes-menu-show-in-explorer = Explorer'da göster
changes-menu-show-in-explorer-macos = Finder'da göster
changes-menu-show-in-explorer-linux = Dosya yöneticisinde göster
changes-discard-title = Değişiklikleri at
changes-discard-description = { $count ->
    [one] { $count } dosyadaki değişiklikler atılsın mı? Bu işlem geri alınamaz.
   *[other] { $count } dosyadaki değişiklikler atılsın mı? Bu işlem geri alınamaz.
}
changes-discard-ok = At
changes-empty-title = Yerel değişiklik yok
changes-empty-description = Çalışma ağacı temiz.
changes-select-title = Dosya seçilmedi
changes-select-description = Değişikliklerini görmek için bir dosya seçin.

diff-hunk-stage = Stage'le
diff-hunk-unstage = Stage'den çıkar
diff-hunk-discard = At…
diff-stage-hunk = Hunk'ı stage'le
diff-unstage-hunk = Hunk'ı stage'den çıkar
diff-discard-hunk = Hunk'ı at…
diff-stage-lines = Seçili satırları stage'le
diff-unstage-lines = Seçili satırları stage'den çıkar
diff-discard-lines = Seçili satırları at
diff-discard-hunk-title = Hunk'ı at
diff-discard-hunk-description = Bu hunk çalışma ağacından atılsın mı? Bu işlem geri alınamaz.
diff-discard-lines-title = Satırları at
diff-discard-lines-description = Seçili satırlar çalışma ağacından atılsın mı? Bu işlem geri alınamaz.
diff-discard-ok = At
diff-previous-change = Önceki değişiklik
diff-next-change = Sonraki değişiklik
diff-wrap-lines = Satırları kaydır
diff-side-by-side = Yan yana
diff-binary-title = İkili dosya
diff-binary-description = İkili bir dosya metin olarak gösterilemez.
diff-too-large-title = Dosya çok büyük
diff-too-large-description = Bu dosya metin olarak gösterilemeyecek kadar büyük.
diff-unchanged-title = Metin değişikliği yok
diff-unchanged-description = Yalnızca dosya modu veya başka bir üst veri değişti.
diff-error-title = Diff yüklenemedi
diff-patch-unavailable = Bu değişiklik hunk'lara bölünemiyor.

commit-subject-placeholder = Başlık
commit-description-placeholder = Açıklama
commit-amend = Son commit'i düzelt
commit-button = Commit
commit-all-button = Hepsini commit'le ({ $count })
commit-staged-button = { $count ->
    [one] { $count } dosyayı commit'le
   *[other] { $count } dosyayı commit'le
}
commit-amend-button = Commit'i düzelt
commit-and-push = Commit'le ve push'la
commit-more = Diğer commit işlemleri
commit-tooltip = Commit (Ctrl+Enter)
commit-tooltip-macos = Commit (⌘↩)
commit-disabled-no-subject = Önce bir başlık girin.
commit-disabled-nothing-staged = Önce bazı değişiklikleri stage'leyin.
changes-unstaged-empty = Değişiklik yok
changes-staged-empty = Stage'de bir şey yok

## History

history-search-placeholder = Commit ara (mesaj, yazar, SHA)
history-filters-show = Filtreleri göster
history-filters-hide = Filtreleri gizle
history-uncommitted = Commit edilmemiş değişiklikler ({ $count })
history-empty-title = Henüz commit yok
history-empty-description = İlk commit'ten sonra geçmiş burada görünür.
history-no-results-title = Eşleşen commit yok
history-no-results-description = Başka bir arama terimi deneyin.
history-failed-title = Geçmiş okunamadı
history-retry = Yeniden dene
history-more-refs = +{ $count }
history-files-all = Tüm dosyalar
history-select-commit = Ayrıntıları görmek için bir commit seçin.
history-uncommitted-description = { $count ->
    [one] Bir dosyada commit edilmemiş değişiklik var.
   *[other] { $count } dosyada commit edilmemiş değişiklik var.
}
history-show-local-changes = Yerel Değişiklikleri göster
history-new-tag-title = Yeni tag
tag-hint = Bir commit'e ad verir, ör. bir sürüm.
history-new-tag-ok = Tag oluştur
history-reset-hard-title = Hard reset
history-reset-hard-description = Mevcut branch { $commit } commit'ine sıfırlansın ve commit edilmemiş tüm değişiklikler silinsin mi? Bu işlem geri alınamaz.
history-reset-hard-ok = Sıfırla ve sil
commit-detail-author = Yazar
commit-detail-committer = Commit eden
commit-detail-sha = SHA
commit-detail-parent-label = { $count ->
    [one] Ebeveyn
   *[other] Ebeveynler
}
commit-detail-when = { $date } { $offset }
commit-detail-person = { $name } <{ $email }>
commit-detail-copy-sha = SHA'yı kopyala
commit-detail-show-message = Mesajı göster
commit-detail-hide-message = Mesajı gizle
commit-detail-committed-by = Commit eden: { $name }, { $date }
commit-detail-root = Kök commit, ebeveyni yok.
commit-detail-files = { $count ->
    [one] Bir dosya değişti
   *[other] { $count } dosya değişti
}
commit-detail-no-files = Değişen dosya yok.
commit-detail-select-file = Değişiklikleri görmek için bir dosya seçin.
commit-detail-select-tree-file = İçeriği görmek için bir dosya seçin.
commit-detail-binary = Bu bir ikili dosya; önizleme yok.
commit-detail-too-large = Bu dosya göstermek için çok büyük ({ $size } bayt).
commit-detail-unchanged = İçerik değişmedi.
size-bytes = { $n } B
size-kilobytes = { $n } KB
size-megabytes = { $n } MB
size-gigabytes = { $n } GB
image-before = Önce
image-after = Sonra
image-added = Eklendi
image-deleted = Silindi
preview-changes = Değişiklikler
preview-rendered = Önizleme
preview-before-after = Önce ve sonra
preview-keys = Anahtarlar
preview-table = Tablo
preview-change-counts = { $added } eklendi · { $changed } değişti · { $removed } silindi
preview-same-data = Veri aynı; yalnızca biçim değişmiş.
preview-data-root = (tüm belge)
preview-unreadable-old = Eski sürüm geçerli bir { $format } değil.
preview-unreadable-new = Yeni sürüm geçerli bir { $format } değil.
preview-cut = Yalnızca ilk { $count } değişiklik listeleniyor.
preview-rows-cut = Yalnızca ilk { $rows } satır gösteriliyor.
preview-all-rows = Tüm satırlar
preview-changed-rows = Değişen satırlar
preview-packages = Paketler
preview-cells = Hücreler
notebook-code-cell = Kod hücresi { $number }
notebook-markdown-cell = Markdown hücresi { $number }
notebook-raw-cell = Ham hücre { $number }
notebook-code = Kod hücresi
notebook-markdown = Markdown hücresi
notebook-raw = Ham hücre
notebook-was = eski sırası { $number }
notebook-added = Eklendi
notebook-removed = Silindi
notebook-edited = Düzenlendi
notebook-outputs-changed = Çıktılar değişti
notebook-output = Çıktı
notebook-unchanged-cells = { $count ->
    [one] 1 hücre değişmedi
   *[other] { $count } hücre değişmedi
}
notebook-image = Görsel · { $format } · { $size }
notebook-other-output = { $mime } çıktısı
notebook-with-outputs = Çıktılarla
notebook-without-outputs = Çıktısız
notebook-all-cells = Tüm hücreler
notebook-changed-cells = Değişen hücreler
notebook-same = Hücreler aynı.
notebook-only-outputs = Yalnızca çıktılar değişti.
notebook-unreadable-old = Eski sürüm okunabilir bir notebook değil.
notebook-unreadable-new = Yeni sürüm okunabilir bir notebook değil.
preview-package-counts = { $added } eklendi · { $updated } güncellendi · { $removed } kaldırıldı
preview-same-packages = Kilitli paketler aynı; yalnızca dosyanın ayrıntıları değişmiş.
preview-unreadable-lockfile-old = Bu lockfile'ın eski sürümü okunamadı.
preview-unreadable-lockfile-new = Bu lockfile'ın yeni sürümü okunamadı.
preview-major = majör
preview-direct = doğrudan
preview-mode = Mod
preview-now-executable = artık çalıştırılabilir
preview-no-longer-executable = artık çalıştırılabilir değil
preview-symlink = Sembolik bağlantı hedefi
preview-lfs = Git LFS'te saklanıyor
preview-submodule = Submodule commit'i
preview-submodule-dirty = commit edilmemiş değişiklikleri var
preview-submodule-added = { $count } yeni commit
preview-submodule-removed = { $count } commit artık dahil değil
preview-submodule-commits-missing = Aradaki commit'ler submodule'ün çalışma kopyasında yok. Listelemek için submodule'ü güncelleyin.
preview-submodule-no-move = Submodule aynı commit'i gösteriyor.
binary-kind-pdf = PDF belgesi
binary-kind-zip = ZIP arşivi
binary-kind-tar = Tar arşivi
binary-kind-gzip = Gzip arşivi
binary-kind-7z = 7-Zip arşivi
binary-kind-rar = RAR arşivi
binary-kind-font = Yazı tipi
binary-kind-web-font = Web yazı tipi
binary-kind-wasm = WebAssembly modülü
binary-kind-sqlite = SQLite veritabanı
binary-kind-elf = Linux programı
binary-kind-exe = Windows programı
binary-kind-macho = macOS programı
binary-kind-unknown = İkili dosya
binary-kind-video = Video
binary-kind-audio = Ses
binary-format = Biçim
binary-duration = Süre
binary-resolution = Çözünürlük
binary-frame-rate = Kare hızı
binary-fps = { $fps } fps
binary-video-codec = Video kodeği
binary-audio-codec = Ses kodeği
binary-sample-rate = Örnekleme hızı
binary-khz = { $khz } kHz
binary-channels = Kanallar
binary-channel-count = { $count ->
    [1] Mono
    [2] Stereo
   *[other] { $count } kanal
}
binary-bit-depth = Bit derinliği
binary-bits = { $bits } bit
binary-bitrate = Bit hızı
binary-kbps = { $kbps } kbit/sn
binary-size-change = { $change } (%{ $percent })
binary-pages = Sayfa
binary-title = Başlık
binary-pdf-version = PDF sürümü
binary-font-family = Aile
binary-font-version = Sürüm
binary-font-glyphs = Glif
binary-contents = İçerik
binary-sample = Örnek
binary-hex = Hex
binary-same-contents = Arşivde aynı dosyalar var.
binary-same-bytes = Baytlar aynı.
binary-differing-rows = { $count } satır farklı, ilki { $offset } adresinde
binary-font-pangram = Pijamalı hasta yağız şoföre çabucak güvendi
binary-font-in-use = Bu yazı tipi Tenon'un kullandığı bir yazı tipiyle aynı adı taşıdığı için gösterilmiyor.
binary-font-unreadable = Bu yazı tipi yüklenemedi.
image-mode-side-by-side = Yan yana
image-mode-swipe = Kaydırmalı
image-mode-onion = Üst üste
image-mode-difference = Fark
image-zoom-in = Yakınlaştır
image-zoom-out = Uzaklaştır
image-zoom-fit = Sığdır
image-zoom-toggle = Bölmeye sığdırma ile gerçek boyut arasında geçiş yap (Ctrl + tekerlek yakınlaştırır)
image-zoom-toggle-macos = Bölmeye sığdırma ile gerçek boyut arasında geçiş yap (⌘ + kaydırma yakınlaştırır)
image-play = Animasyonu oynat
image-pause = Animasyonu durdur
image-size = { $width } × { $height }
image-frames = { $count ->
    [one] 1 kare
   *[other] { $count } kare
}
image-layers = { $count ->
    [one] 1 katman
   *[other] { $count } katman
}
image-view-image = Resim
image-view-grid = Izgara
image-view-animate = Animasyon
image-pixel-crisp = Keskin pikseller (en yakın komşu)
image-pixel-smooth = Yumuşak pikseller
image-pixel-grid = Piksel ızgarası (%400+)
image-backdrop-checker = Arka plan: Dama tahtası
image-backdrop-checker-light = Arka plan: Açık dama tahtası
image-backdrop-solid-dark = Arka plan: Koyu
image-backdrop-solid-light = Arka plan: Açık
image-backdrop-solid-neutral = Arka plan: Nötr gri
image-jump-change = Değişen alana odaklan
image-next-changed-frame = Sonraki değişen kare
image-changed-frames = { $count ->
    [one] 1 kare değişti
   *[other] { $count } kare değişti
}
image-frame-counter = { $current } / { $total }
image-prev-frame = Önceki kare
image-next-frame = Sonraki kare
image-fps = { $fps } fps
image-fps-tooltip = Animasyon hızı (değiştirmek için tıkla)
image-sheet-grid = { $width } × { $height } · { $count }k
image-sheet-grid-tooltip = Sprite kare boyutu (algılanan boyutlar arasında geçmek için tıkla)
image-tag-all = Tüm kareler
image-tag-tooltip = Animasyon etiketi (değiştirmek için tıkla)
image-difference-comparing = Pikseller karşılaştırılıyor…
image-difference-none = Hiçbir piksel değişmedi
image-difference-changed = { $count ->
    [one] 1 piksel değişti (%{ $percent })
   *[other] { $count } piksel değişti (%{ $percent })
}
image-difference-unavailable = Bu resimler piksel piksel karşılaştırılamıyor
menu-commit-checkout = Checkout
menu-commit-new-branch = Yeni branch…
menu-commit-new-tag = Yeni tag…
menu-commit-cherry-pick = Cherry-pick
menu-commit-revert = Revert
menu-commit-reset = '{ $head }' branch'ini buraya sıfırla
menu-commit-reset-soft = Soft: tüm değişiklikler kalır
menu-commit-reset-mixed = Mixed: değişiklikler unstaged kalır
menu-commit-reset-hard = Hard: tüm değişiklikler silinir
menu-commit-copy-sha = SHA'yı kopyala
commit-reword-title = Commit mesajını düzenle
commit-reword-ok = Kaydet
menu-commit-open-in-browser = Tarayıcıda aç
menu-commit-copy-message = Mesajı kopyala

## Console view (until the window exists)

console-watching = İzlenen konum: { $path }. Çıkmak için Ctrl+C'ye basın.
console-usage = Kullanım: tenon --console REPO_YOLU

## Credentials

credential-title = Kimlik doğrulama
credential-ok = Devam et
credential-host-title = Bilinmeyen sunucu
credential-host-trust = Güven ve bağlan

## Clone and init

clone-title = Clone
clone-hint = Uzak bir depoyu bu bilgisayara kopyalar.
clone-url = URL
clone-url-placeholder = https://github.com/sahip/repo.git
clone-folder = Klasör
clone-browse = Klasör seç
folder-path-title = Klasör yolu
folder-path-description = Burada sistemin klasör penceresi açılamıyor. Klasörün yolunu yazın.
clone-name = Ad
clone-recursive = Submodule'leri de clone'la
clone-ok = Clone'la
clone-in-progress = { $path } konumuna clone'lanıyor…
init-title = Yeni repo
init-failed = Repo oluşturulamadı

## Submodules

sidebar-submodules = Submodule'ler
submodule-not-initialized = başlatılmamış
submodule-modified = değişmiş
menu-submodule-open = Aç
menu-submodule-update = Güncelle
menu-submodule-remove = Kaldır…
menu-submodule-add = Submodule ekle…
menu-submodules-update = Tümünü güncelle
menu-submodules-sync = URL'leri eşitle
submodule-add-title = Submodule ekle
submodule-add-hint = Bu deponun içine başka bir depo ekler.
submodule-add-ok = Ekle
submodule-path = Yol
submodule-path-description = Repo köküne göre nereye konacağı.
submodule-branch = Branch
submodule-branch-placeholder = İsteğe bağlı: izlenecek branch
submodule-remove-title = Submodule'ü kaldır
submodule-remove-description = “{ $path }” submodule'ü çalışma ağacından, index'ten ve .gitmodules'tan kaldırılsın mı? Kaldırma stage'lenir; bitirmek için commit et.
submodule-remove-ok = Kaldır

## Remotes

menu-remote-add = Remote ekle…
menu-remote-copy-url = URL'yi kopyala
menu-copy-name = Adı kopyala
menu-branch-track = Takip edilen uzak branch
menu-branch-untrack = İzlemeyi bırak
menu-branch-fast-forward = İleri sar: '{ $upstream }'
remote-add-title = Remote ekle
remote-name = Ad
remote-url = URL
remote-add-ok = Ekle
remote-remove-title = Remote'u kaldır
remote-remove-description = { $remote } remote'u ve remote branch'leri kaldırılsın mı? Sunucudaki repoya dokunulmaz.
remote-remove-ok = Kaldır

conflict-summary = { $count ->
    [one] { $count } çakışma, { $resolved } çözüldü
   *[other] { $count } çakışma, { $resolved } çözüldü
}
conflict-none-left = Çakışma işareti kalmadı
conflict-none-left-description = Dosyayı olduğu gibi stage etmek için çözüldü olarak işaretleyin.
merge-ours = Sizinki
merge-result = Sonuç
merge-theirs = Gelen
merge-take-ours = Bu değişikliği sonuca al
merge-append-ours = Bu değişikliği alınanın arkasına ekle
merge-take-theirs = Bu değişikliği sonuca al
merge-append-theirs = Bu değişikliği alınanın arkasına ekle
merge-ignore = Bu değişikliği dışarıda bırak
merge-edit = Sonucu düzenle
merge-reset = Bu çakışmadaki seçimleri geri al
merge-edit-title = Sonucu düzenle
merge-edit-hint = Bu metin, birleştirilen dosyada çakışmanın yerine geçer.
merge-edit-ok = Uygula
merge-previous = Önceki çakışma
merge-next = Sonraki çakışma
conflict-take-ours = Bizimkini al
conflict-take-ours-tooltip = Tüm dosyayı mevcut dalın sürümüyle çöz
conflict-take-theirs = Onlarınkini al
conflict-take-theirs-tooltip = Tüm dosyayı gelen dalın sürümüyle çöz
conflict-mark-resolved = Çözüldü olarak işaretle
conflict-mark-resolved-tooltip = Birleştirilmiş dosyayı kaydet ve stage'e al
conflict-stage-resolved = Çözülenleri stage'e al
conflict-stage-resolved-tooltip = Bütün çakışmaları çözülmüş dosyaları stage'e al: çakışma editöründe seçimi tamamlanmış ya da içinde çakışma işareti kalmamış olanlar
conflict-stage-resolved-none = Stage'e alınacak çözülmüş çakışmalı dosya yok
conflict-resolve-all-first = Önce tüm çakışmaları çöz
conflict-binary-title = Çakışan ikili dosya
conflict-too-large-title = Çakışan dosya çok büyük
conflict-opaque-description = Hangi sürümün kalacağını seç.
conflict-missing-title = Bir tarafta silinmiş
conflict-missing-description = Dosyanın kalıp kalmayacağını seç.

## Diff options

diff-ignore-whitespace = Boşlukları yok say
diff-less-context = Daha az bağlam satırı
diff-more-context = Daha fazla bağlam satırı
diff-entire-file = Tüm dosyayı göster
diff-unified = Tek sütun
diff-options = Seçenekler
diff-options-title = Diff seçenekleri
diff-options-scope = Tüm diff'lere uygulanır
diff-options-saved = Tercihlerinle kaydedilir
diff-options-reset = Sıfırla
diff-ignore-whitespace-hint = Yalnızca boşluk ve sekme değişikliklerini gizler
diff-entire-file-hint = Yalnızca değişiklikleri ve çevresini değil, tüm dosyayı gösterir
diff-wrap-lines-hint = Uzun satırlar bir sonraki satırda devam eder
diff-context-label = Bağlam satırları
diff-context-hint = Her değişikliğin çevresindeki değişmemiş satırlar
diff-context-hint-entire = Tüm dosya gösterilirken kullanılmaz
diff-layout = Düzen
diff-change-position = { $current } / { $total }
diff-change-position-label = Değişiklik { $current } / { $total }
diff-more-actions = Dosya işlemleri
diff-stage-file = Dosyayı stage'le
diff-unstage-file = Dosyayı stage'den çıkar
diff-stage-lines-count = { $count ->
    [one] 1 satırı stage'le
   *[other] { $count } satırı stage'le
}
diff-unstage-lines-count = { $count ->
    [one] 1 satırı stage'den çıkar
   *[other] { $count } satırı stage'den çıkar
}

## Repository settings

repo-settings-name = Kullanıcı adı
repo-settings-email = E-posta
repo-settings-identity-description = Yalnızca bu repodaki commit'lerde kullanılır. Global git kimliğini kullanmak için boş bırakın.
repo-config-entries = .git/config içindeki diğer girişler
repo-config-empty = Başka giriş yok.
repo-config-value = Değer
repo-config-add = Giriş ekle
repo-config-remove = Girişi kaldır
repo-config-invalid-key = Anahtarlar bölüm.ad biçimindedir, örneğin core.autocrlf.
repo-config-duplicate-key = Bu anahtar zaten listede.
repo-config-description = Bunlar yalnızca bu repoda geçerlidir ve global git ayarlarınızı geçersiz kılar. Boş bir değer anahtarı kaldırır. Birden çok değeri olan anahtarlar burada yalnızca kaldırılabilir.

## Custom commands

palette-custom = Özel komutlar
palette-hint-move = ↑↓ gezinmek için
palette-hint-run = Enter çalıştırmak için
palette-hint-close = Esc kapatmak için
preferences-commands = Özel komutlar
preferences-commands-placeholder = Geçen hafta = log --oneline --since="1 week ago"
preferences-commands-description = Her satıra bir tane: bir ad, "=", ardından git argümanları. ${"{"}branch{"}"} geçerli branch, ${"{"}head{"}"} geçerli commit'tir. Komut paletinden (Ctrl+K) çalıştırılır.
preferences-commands-description-macos = Her satıra bir tane: bir ad, "=", ardından git argümanları. ${"{"}branch{"}"} geçerli branch, ${"{"}head{"}"} geçerli commit'tir. Komut paletinden (⌘K) çalıştırılır.
preferences-hosting = Hosting servisleri
preferences-hosting-description = Şirket içi GitLab ya da Bitbucket Server gibi kendi sunucularınız; böylece Tarayıcıda aç ve Pull request oluştur doğru sayfaları açar. Web adresini yalnızca site https://host adresinde değilse doldurun.
preferences-hosting-host = Host
preferences-hosting-host-placeholder = git.example.com
preferences-hosting-kind = Servis
preferences-hosting-web = Web adresi
preferences-hosting-web-placeholder = İsteğe bağlı
preferences-hosting-add = Sunucu ekle
preferences-hosting-remove = Kaldır
hosting-kind-github = GitHub, Gitea ya da Forgejo
hosting-kind-gitlab = GitLab
hosting-kind-bitbucket = Bitbucket Cloud
hosting-kind-bitbucket-server = Bitbucket Server / Data Center
custom-command-invalid = Komutta kapanmamış bir tırnak var.
custom-command-no-output = Komut hiçbir şey yazdırmadı.
dialog-close = Kapat

## Interactive rebase

menu-commit-merge = '{ $head }' branch'ine merge et…
menu-commit-rebase = '{ $head }' branch'ini bu commit üzerine rebase et
menu-commit-interactive-rebase = Interactive rebase…
rebase-title = Interactive rebase
rebase-hint = Commitleri yeniden sırala, birleştir, mesajını değiştir ya da at; sonra yeniden uygula.
rebase-description = { $count ->
    [one] Seçilenden sonraki { $count } commit, en eskisi önce. Ne olacağını seçin.
   *[other] Seçilenden sonraki { $count } commit, en eskisi önce. Her birine ne olacağını seçin ve sıralarını değiştirin.
}
rebase-start = Rebase
rebase-todo = Todo listesi
rebase-pick = Pick
rebase-reword = Reword
rebase-edit = Edit
rebase-squash = Squash
rebase-fixup = Fixup
rebase-drop = Drop
rebase-move-up = Yukarı taşı
rebase-move-down = Aşağı taşı
rebase-nothing = Geçerli branch'te bu commit'ten sonra rebase edilecek commit yok.
rebase-problem-all-dropped = Tüm commit'ler drop ediliyor; en az birini tutun.
rebase-problem-first-melds = Tutulan ilk commit squash ya da fixup olamaz: öncesinde birleşeceği bir commit yok.

## Patches

menu-commit-save-patch = Patch olarak kaydet…
patch-saved = Patch kaydedildi: { $path }
patch-save-failed = Patch kaydedilemedi
patch-apply-title = Patch uygula…
patch-apply-failed = Patch okunamadı

## Worktrees

sidebar-worktrees = Worktree'ler
menu-new-branch = Yeni branch…
menu-new-worktree = Yeni worktree…
menu-branch-worktree = Yeni worktree'de checkout yap…
menu-worktree-switch = Bu worktree'ye geç
menu-worktree-open = Yeni sekmede aç
menu-worktree-remove = Worktree'yi kaldır…
menu-worktree-move = Taşı…
menu-worktree-lock = Kilitle
menu-worktree-unlock = Kilidi aç
menu-worktrees-prune = Silinmiş worktree'leri temizle
worktree-switch-failed = Worktree'ye geçilemedi
worktree-missing = klasör yok
worktree-move-title = Worktree'yi taşı
worktree-move-description = { $path } konumundaki worktree şuraya taşınacak:
worktree-move-ok = Taşı
worktree-add-title = Yeni worktree
worktree-add-description = { $branch } şu konumda yeni bir worktree'ye checkout edilecek:
worktree-add-ok = Worktree oluştur
worktree-new-title = Yeni branch ile yeni worktree
worktree-branch = Branch
worktree-path = Konum
worktree-remove-title = Worktree'yi kaldır
worktree-remove-description = { $path } konumundaki worktree kaldırılsın mı? Klasörü silinir; branch kalır.
worktree-remove-ok = Kaldır

## Pull and push dialogs

pull-title = Pull
pull-hint = Uzak branch'teki yeni commitleri geçerli branch'e getirir.
pull-ok = Pull
pull-remote-branch = Remote branch
pull-choose-branch = Bir branch seçin
pull-rebase = Merge yerine rebase yap
pull-autostash = Yerel değişiklikleri stash'le ve geri uygula
pull-no-remote-branches = Pull yapılacak remote branch yok. Önce fetch yapın.
# Hiç remote'u olmayan bir repoda Fetch, Pull ya da Push.
sync-no-remote = Bu reponun henüz bir remote'u yok.
push-title = Push
push-hint = İşaretli yerel branch'lerin commitlerini uzak depoya gönderir.
push-ok = Push
push-branches = Branch'ler
push-to = Hedef
push-track = Takip et
push-pending-new = yeni branch
push-pending-up-to-date = güncel
push-pending-ahead = ↑ { $ahead }
push-pending-behind = ↓ { $behind }
push-pending-diverged = ↑ { $ahead } ↓ { $behind }
push-tags = Tüm tag'leri push'la
push-force = Force push
push-force-description = Remote branch'in üzerine yazar; son fetch'inizden bu yana başkası push yaptıysa yazmaz (--force-with-lease).
# Asked before forcing main, master or develop.
push-force-shared = Uzak repodaki branch'in üzerine yazılsın mı: { $branch }? Geçmişini yeniden yazdınız; değişecek commitlerin üzerinde başkalarının çalışması olabilir.
# A rejected push of a branch that was rebased or amended; the button is push-force.
push-rewritten = Bu branch'in geçmişini son push'tan bu yana yeniden yazdınız. Force push, uzaktaki eski commitlerin yerine yenilerini koyar.
push-no-remote = Bu repoda remote yok.
push-detached = Push için bir branch'e checkout yapın.
file-menu-history = Dosya geçmişi
file-menu-blame = Blame
file-tab-history = Geçmiş
file-tab-blame = Blame
file-history-empty = Bu dosyayı değiştiren commit yok.
file-history-select = Bu dosyada yaptığı değişikliği görmek için bir commit seçin.
file-blame-empty = Bu dosya boş.
file-blame-uncommitted = Henüz commit'lenmedi
file-blame-tooltip = { $summary } ({ $author }, { $date })

## Ignoring files

changes-menu-open = Aç
changes-menu-ignore = Yoksay
changes-ignore-file = Bu dosyayı yoksay
changes-ignore-extension = Tüm { $pattern } dosyalarını yoksay
changes-ignore-folder = { $folder } klasörünü yoksay

## New tag dialog

tag-commit = Commit
tag-name = Ad
tag-message = Mesaj
tag-message-description = İsteğe bağlı; mesaj yazılırsa tag annotated olur.
tag-push = { $remote } remote'una push'la

## Delete tag dialog

tag-delete-title = Tag'i sil
tag-delete-description = Bu tag silinsin mi: { $name }?
tag-delete-description-remotes = Bu tag silinsin mi: { $name }? Remote'ta kalırsa bir sonraki fetch onu geri getirebilir.
tag-delete-remote = { $remote } remote'undan da sil
tag-delete-ok = Sil

## git-flow

toolbar-git-flow = Git Flow
flow-init-title = git-flow'u kur
flow-settings-title = git-flow ayarları
flow-init-ok = Kaydet
flow-main-branch = Ana dal
flow-develop-branch = Geliştirme dalı
flow-feature-prefix = Özellik öneki
flow-release-prefix = Sürüm öneki
flow-hotfix-prefix = Acil düzeltme öneki
flow-tag-prefix = Sürüm etiketi öneki
flow-start-feature = Özellik başlat…
flow-start-release = Sürüm başlat…
flow-start-hotfix = Acil düzeltme başlat…
flow-start-feature-title = Özellik başlat
flow-start-release-title = Sürüm başlat
flow-start-hotfix-title = Acil düzeltme başlat
flow-feature-name = Ad
flow-version = Sürüm
flow-start-description = { $base } dalından { $branch } dalı oluşturulur.
flow-start-ok = Başlat
flow-finish-title = { $branch } dalını bitir
flow-finish-description = { $branch } dalı { $develop } dalıyla birleştirilir.
flow-finish-tagged-description = { $branch } dalı { $main } dalıyla birleştirilir, { $tag } olarak etiketlenir ve { $develop } dalıyla da birleştirilir.
flow-tag-message = Etiket mesajı
flow-keep-branch = Dalı koru
flow-finish-ok = Bitir

## Git LFS

changes-menu-lfs = Git LFS
changes-lfs-file = Bu dosyayı izle
changes-lfs-extension = Tüm { $pattern } dosyalarını izle
changes-lfs-lock = Bu dosyayı kilitle
changes-lfs-unlock = Bu dosyanın kilidini aç
changes-lfs-unlock-force = Kilidi zorla aç (başka kullanıcının kilidi)
lfs-fetch = Git LFS: Fetch
lfs-pull = Git LFS: Pull
lfs-push = Git LFS: Push
lfs-prune = Git LFS: Eski nesneleri temizle
lfs-install = Git LFS: Bu depoya kur

## Local Changes view

changes-view-tree = Klasör ağacı olarak göster
changes-view-list = Liste olarak göster
commit-recent-messages = Son commit mesajları

## Comparing

menu-commit-compare-head = HEAD ile karşılaştır
menu-commit-compare-worktree = Yerel değişikliklerle karşılaştır
compare-head-title = { $commit } → HEAD
compare-worktree-title = { $commit } → çalışma ağacı
compare-same = Fark yok.
menu-commit-compare-selected = { $commit } ile karşılaştır
compare-commits-title = { $commit } → { $other }
preferences-diff = Kod ve diff'ler
preferences-syntax-highlight = Sözdizimi renklendirme
preferences-code-font-size = Kod yazı boyutu
time-am = ÖÖ
time-pm = ÖS
date-today = Bugün { $time }
date-yesterday = Dün { $time }
date-day-month = { $day } { $month ->
    [1] Oca
    [2] Şub
    [3] Mar
    [4] Nis
    [5] May
    [6] Haz
    [7] Tem
    [8] Ağu
    [9] Eyl
    [10] Eki
    [11] Kas
   *[12] Ara
}
preferences-date-format = Tarih ve saat
changes-menu-stash = Stash'le
menu-remote-edit = Düzenle…
remote-edit-title = Remote'u düzenle
remote-edit-ok = Kaydet

# The commit menu: the refs on the commit and the interactive rebase quick actions.
menu-commit-interactive-rebase-submenu = Interactive rebase
menu-commit-quick-reword = Mesajı düzenle (reword)…
menu-commit-quick-edit = Düzenle (edit)
menu-commit-quick-squash = Üstteki commit'e kat (squash)
menu-commit-quick-fixup = Üstteki commit'e kat, mesajı at (fixup)
menu-commit-quick-drop = Commit'i at (drop)…
rebase-quick-not-on-branch = Bu commit geçerli branch'in birinci-ebeveyn hattında değil, burada rebase edilemez.
rebase-drop-title = Commit'i at
rebase-drop-description = { $commit } “{ $subject }” geçerli branch'ten çıkarılsın mı? Değişiklikleri kaybolur.
rebase-drop-ok = At
state-hint-conflicts = Çakışmaları Yerel Değişiklikler'de çözüp stage'leyin, sonra Devam et'e basın.
state-hint-rebase-stopped = Durulan commit: { $commit }. Gerekeni değiştirip commit'i amend edin, sonra Devam et'e basın.
rebase-squash-title = Üstteki commit'e kat (squash)
rebase-squash-ok = Squash

## Start page

start-title = Başlangıç
start-open-folder = Klasör aç… (Ctrl+O)
start-open-folder-macos = Klasör aç… (⌘O)
start-no-repositories = Henüz repo yok. Bir repo açın ya da Tercihler'den kaynak klasör ekleyin.
start-recent = Son açılanlar
start-open = Aç
start-menu-forget = Son açılanlardan kaldır
# Klasörü artık olmayan repoların yerine geçen satır.
start-missing = { $count ->
    [one] { $count } repo bulunamadı
   *[other] { $count } repo bulunamadı
}
start-missing-show = Göster
start-missing-hide = Gizle
start-missing-forget = Listeden kaldır
start-missing-forgotten = { $count ->
    [one] { $count } repo listeden kaldırıldı
   *[other] { $count } repo listeden kaldırıldı
}
start-menu-rescan = Repoları yeniden tara
start-tab-summary = Özet
start-tab-statistics = İstatistikler
start-branch = Branch
start-uncommitted = Commit edilmemiş dosyalar
start-commits = Commit'ler
start-first-commit = İlk commit
start-last-commit = Son commit
start-remotes = Remote'lar
start-none = Yok
start-branches = Branch'ler
start-tags = Tag'ler
start-recent-commits = Son commit'ler
start-commit-by = { $author }, { $age }
start-range-all = Tüm zamanlar
start-range-year = Son 1 yıl
start-range-half-year = Son 6 ay
start-range-month = Son 30 gün
start-no-commits = Bu dönemde commit yok.
start-commits-per-month = Aylık commit'ler
start-all-contributors = Tüm katkıda bulunanlar
start-top-contributors = En çok katkıda bulunanlar
start-others = Diğerleri
start-author-commits = { $count ->
   *[other] { $count } commit
}
age-just-now = az önce
age-minutes = { $count ->
   *[other] { $count } dakika önce
}
age-hours = { $count ->
   *[other] { $count } saat önce
}
age-days = { $count ->
   *[other] { $count } gün önce
}
age-months = { $count ->
   *[other] { $count } ay önce
}
age-years = { $count ->
   *[other] { $count } yıl önce
}

## Görünür sonucu olmayan işlemler için geri bildirim

copied-to-clipboard = Panoya kopyalandı
start-rescan-done = { $count ->
   *[other] Kaynak klasörlerde { $count } repo bulundu
}
start-rescan-no-folders = Aranacak kaynak klasör yok. Tercihler > Genel'den ekleyin.
op-done-fetch = Fetch tamamlandı
op-done-pull = Pull tamamlandı
op-done-push = Push tamamlandı
op-done-push-tag = Tag push'landı: { $name } → { $remote }
op-done-submodule-update = Submodule'ler güncellendi
op-done-submodule-sync = Submodule URL'leri eşitlendi
op-done-lfs-install = Bu repo için Git LFS kuruldu
op-done-lfs-fetch = LFS nesneleri indirildi
op-done-lfs-pull = LFS dosyaları indirildi ve çıkarıldı
op-done-lfs-push = LFS nesneleri yüklendi
op-done-lfs-prune = Eski LFS nesneleri silindi
op-done-lfs-lock = Kilitlendi: { $path }
op-done-lfs-unlock = Kilit kaldırıldı: { $path }
launch-failed = Başlatılamadı: { $program }

## View menu toggles, the header's sidebar button and Open in menu, bisect, SSH keys

menu-hide-sidebar = Kenar çubuğunu gizle
menu-hide-details = Commit ayrıntılarını gizle
menu-show-head = HEAD'i göster
menu-hide-tags = Etiketleri gizle
menu-hide-stashes = Commit listesinde stash'leri gizle
menu-lost-commits = Kayıp commit'leri göster (reflog)
menu-first-parent = Tüm merge'leri daralt (ilk ebeveyn)
menu-active-branch = Etkin dala göre süz
menu-bar-new-tag = Yeni etiket…
menu-flow-finish = Geçerli dalı bitir…
menu-flow-setup = git-flow ayarları…
menu-bisect = Bisect
menu-bisect-start = Bisect'i başlat
menu-bisect-good = Çıkarılmış commit'i iyi olarak işaretle
menu-bisect-bad = Çıkarılmış commit'i kötü olarak işaretle
menu-bisect-skip = Çıkarılmış commit'i atla
menu-bisect-reset = Bisect'i durdur
menu-statistics = Depo istatistikleri
menu-ssh-keys = SSH anahtarlarını yapılandır…
menu-accounts = Hesaplar…
menu-commit-copy-info = Commit bilgisini kopyala
header-show-sidebar = Kenar çubuğunu göster
header-hide-sidebar = Kenar çubuğunu gizle
header-open-in = Şurada aç
header-open-in-tooltip = Depoyu Dosya Gezgini'nde, bir terminalde ya da bir düzenleyicide aç
header-open-in-tooltip-macos = Depoyu Finder'da, bir terminalde ya da bir düzenleyicide aç
header-open-in-tooltip-linux = Depoyu dosya yöneticisinde, bir terminalde ya da bir düzenleyicide aç
header-open-terminal = Terminal
flow-finish-none = Çıkarılmış dal bir git-flow feature, release ya da hotfix dalı değil.
bisect-not-running = Çalışan bir bisect yok. Depo > Bisect'ten başlatabilirsiniz.
bisect-started = Bisect başladı. İyi ve kötü birer commit işaretleyin.
bisect-waiting = İşaretlendi. Şimdi öbür türden bir commit işaretleyin.
bisect-testing = { $revisions ->
    [one] Denenecek bir commit kaldı
   *[other] Denenecek { $revisions } commit kaldı
}; sıradaki çıkarıldı. { $steps ->
    [0] Bu son adım.
    [one] Yaklaşık bir adım daha.
   *[other] Yaklaşık { $steps } adım daha.
}
bisect-found-title = İlk kötü commit bulundu
bisect-found = { $commit } { $subject }
bisect-stopped = Bisect durduruldu; başladığı yere dönüldü.
bisect-band = Bisect sürüyor: çıkarılmış commit'i deneyin, sonra işaretleyin.
bisect-good = İyi
bisect-bad = Kötü
bisect-skip = Atla
bisect-reset = Durdur
bisect-mark-good = Bisect: iyi olarak işaretle
bisect-mark-bad = Bisect: kötü olarak işaretle
bisect-run = Komut çalıştır…
bisect-run-title = Her adımda bir komut çalıştır
bisect-run-hint = Çıkış kodu çıkarılmış commit'i işaretler: 0 iyi, 125 atla, 1-127 arası kötü.
bisect-run-ok = Çalıştır
bisect-running = Bisect sürüyor: komut her adımda çalıştırılıyor…
bisect-run-cancel = İptal
bisect-run-cancelled = Komut durduruldu; bisect sürüyor.
ssh-title = SSH anahtarları
ssh-hint = Git, deponun bulunduğu yerin anahtarlarıyla oturum açar: Windows ya da bir WSL dağıtımı.
ssh-hint-macos = Git, ~/.ssh içindeki anahtarlarla oturum açar.
ssh-hint-linux = Git, ~/.ssh içindeki anahtarlarla oturum açar.
ssh-place-windows = Windows
ssh-place-windows-macos = macOS
ssh-place-windows-linux = Linux
ssh-comment-placeholder = Açıklama, genellikle e-posta adresiniz
ssh-new-key = Yeni anahtar
ssh-generate = Anahtar oluştur
ssh-generated = { $file } oluşturuldu. Barındırma hizmetinizin SSH ayarlarına ekleyin.
ssh-generate-failed = Anahtar oluşturulamadı
ssh-list-failed = Anahtarlar okunamadı: { $error }
ssh-no-keys = Burada henüz SSH anahtarı yok.
ssh-no-comment = Açıklama yok
ssh-copy = Kopyala
ssh-add-hint = Açık anahtarı hesabınıza ekleyin:
ssh-open-github = GitHub SSH ayarları
menu-remote-auto-fetch = Otomatik fetch et
start-menu-rename = Yeniden adlandır…
start-menu-folder-name = Klasörün adını kullan
start-menu-color = Renk
start-menu-no-color = Renk yok
start-menu-group = Gruba taşı
start-menu-new-group = Yeni grup…
start-menu-no-group = Grup yok
start-new-group-title = Yeni grup
start-new-group-description = Başlangıç sayfası grubun depolarını grubun adı altında listeler.
start-new-group-ok = Taşı
start-rename-title = Depoyu yeniden adlandır
start-rename-description = Bu adı yalnızca Başlangıç sayfası gösterir; klasör kendi adını korur.
start-rename-ok = Yeniden adlandır
label-red = Kırmızı
label-orange = Turuncu
label-yellow = Sarı
label-green = Yeşil
label-blue = Mavi
label-purple = Mor
menu-next-pane = Sonraki panel

## Repository > Measure performance
menu-measure-performance = Performansı ölç…
perf-title = Performansı ölç
perf-hint = Tenon'un bu repoyu ne kadar hızlı okuduğu, pencerenin okuduğu yoldan ölçülür.
perf-start = Başlat
perf-again = Yeniden ölç
perf-running = Ölçülüyor: { $step }…
perf-live-option = Canlı güncellemeyi de ölç (repoya küçük bir dosya yazar ve siler)
perf-intro = Status, branch'ler, geçmiş ve bir diff birkaç kez ölçülür, ardından reponun büyüklüğüne bakılır. Birkaç saniye sürer.
perf-step-status = Status
perf-step-refs = Branch'ler ve tag'ler
perf-step-log = Geçmiş
perf-step-diff = Diff
perf-step-live = Canlı güncelleme
perf-ms = { $n } ms
perf-median = Ortanca
perf-slowest = En yavaş
perf-skipped = Atlandı
perf-live-timeout = Değişiklik 3 saniye içinde geri gelmedi. Repo izlenmiyor olabilir ya da test dosyasını yok sayıyor olabilir.
perf-rating-fast = Hızlı
perf-rating-fine = İyi
perf-rating-slow = Yavaş
perf-timings = Süreler
perf-repository = Repo
perf-tips = Öneriler
perf-no-tips = İyileştirilecek bir şey yok: bu repo iyi durumda.
perf-apply = Uygula
perf-copy-command = Komutu kopyala
perf-applied = Uygulandı: { $title }
perf-tip-applied = Uygulandı
perf-apply-failed = Öneri uygulanamadı
perf-copy = Sonuçları kopyala
perf-fact-tracked = İzlenen dosyalar
perf-fact-changed = Değişen dosyalar
perf-fact-untracked = İzlenmeyen dosyalar
perf-fact-commits = HEAD'deki commit'ler
perf-fact-loose = Gevşek nesneler
perf-fact-packed = Paketlenmiş nesneler
perf-fact-objects = { $count } ({ $size })
perf-fact-packs = { $packs ->
        [one] 1 pakette { $count } ({ $size })
       *[other] { $packs } pakette { $count } ({ $size })
    }
perf-fact-watched = İzlenen klasörler
perf-fact-watched-of = { $watched } / { $limit }
perf-fact-watched-recursive = Klasörün tamamı, tek bir izlemeyle
perf-fact-system = Okunduğu sistem
perf-summary-title = Tenon { $version } performans ölçümü
perf-summary-path = Repo: { $path }
perf-summary-timing = ortanca { $median }, en yavaş { $slowest }
perf-summary-failed = başarısız: { $reason }
perf-tip-pack-title = Nesne deposunu paketle
perf-tip-pack-body = { $packs ->
        [0] { $loose } nesne ayrı ayrı dosyalarda duruyor. git gc bunları paketler; geçmiş ve diff'ler daha hızlı okunur.
        [one] { $loose } nesne ayrı ayrı dosyalarda, 1 paketin yanında duruyor. git gc bunları bir araya paketler; geçmiş ve diff'ler daha hızlı okunur.
       *[other] { $loose } nesne ayrı ayrı dosyalarda, geri kalanı { $packs } pakete dağılmış durumda. git gc bunları bir araya paketler; geçmiş ve diff'ler daha hızlı okunur.
    }
perf-tip-untracked-cache-title = Untracked cache'i aç
perf-tip-untracked-cache-body = git yeni dosya olmayan klasörleri hatırlar, böylece status her seferinde hepsine bakmak zorunda kalmaz.
perf-tip-many-files-title = git'in çok dosyalı repo ayarlarını kullan
perf-tip-many-files-body = feature.manyFiles, git'in bu büyüklükteki repolar için önerdiği index biçimini ve önbellekleri açar.
perf-tip-fsmonitor-title = git'in dosya sistemi izleyicisini aç
perf-tip-fsmonitor-body = Windows'ta git, her dosyayı tek tek kontrol etmek yerine hangi dosyaların değiştiğini sisteme sorabilir; büyük repolarda status çok hızlanır.
perf-tip-fsmonitor-body-macos = macOS'ta git, her dosyayı tek tek kontrol etmek yerine hangi dosyaların değiştiğini sisteme sorabilir; büyük repolarda status çok hızlanır.
perf-tip-untracked-title = Çok sayıda izlenmeyen dosya
perf-tip-untracked-body = { $count } dosya izlenmiyor ve her status bunları listeliyor. Derleme çıktılarını ve bağımlılıkları .gitignore'a ekle.
perf-tip-watch-limit-title = Dosya izleme sınırına yaklaşıldı
perf-tip-watch-limit-body = Sistemin Tenon'a izin verdiği { $limit } klasörden { $watched } tanesi kullanılıyor. Sınır aşılınca bazı klasörlerdeki değişiklikler kaçırılır. Sınırı yükseltmek yönetici yetkisi ister.

## Checkpoints and the Worktrees overview

checkpoint = Kontrol noktası
checkpoint-tooltip = Dosyaların şimdiki halini kaydet; sonra o andan beri neyin değiştiğini gör
checkpoint-tooltip-saved = Kontrol noktası { $age } kaydedildi
checkpoint-tooltip-changed = { $count ->
    [one] Kontrol noktası { $age } kaydedildi. O zamandan beri 1 dosya değişti.
   *[other] Kontrol noktası { $age } kaydedildi. O zamandan beri { $count } dosya değişti.
}
checkpoint-show = Kontrol noktasından beri değişenler
checkpoint-set = Buraya kontrol noktası koy
checkpoint-move = Kontrol noktasını buraya taşı
checkpoint-clear = Kontrol noktasını kaldır
menu-checkpoint-set = Buraya kontrol noktası koy
checkpoint-saved = Kontrol noktası kaydedildi. Bundan sonraki değişiklikler “Kontrol noktasından beri değişenler” altında görünür.
checkpoint-cleared = Kontrol noktası kaldırıldı.
checkpoint-changes-title = Kontrol noktasından beri değişenler
checkpoint-same = Kontrol noktasından beri hiçbir şey değişmedi.
menu-worktrees-overview = Worktree'lere genel bakış
worktrees-title = Worktree'ler
worktrees-hint = Bu reponun bütün worktree'leri; içlerinde çalışma sürerken güncel kalır.
worktrees-current = bu sekme
worktrees-clean = değişiklik yok
worktrees-changes = { $count ->
    [one] 1 değişen dosya
   *[other] { $count } değişen dosya
}
worktrees-open = Geç

## Requests from the command line

cli-usage =
    Kullanım:
      tenon [REPO] [--commit REVİZYON | --diff BAŞLANGIÇ[..BİTİŞ]]
      tenon tabs [--json]
      tenon group add AD REPO... [--color RENK] [--json]
      tenon group remove REPO... [--json]
      tenon group rename AD YENİ_AD [--json]
      tenon group color AD RENK|none [--json]
      tenon group collapse|expand AD [--json]
      tenon close REPO... [--json]
    Renkler: red, orange, yellow, green, blue, purple
cli-no-folder = “{ $path }” diye bir klasör yok.
cli-no-settings = Tenon ayarları için bir klasör bulamadı.
cli-no-answer = Açık olan Tenon yanıt vermedi. Eski bir sürüm olabilir: güncelleyin ya da kapatıp yeniden deneyin.
cli-unknown-group = “{ $name }” adında bir grup yok.
cli-unknown-repo = “{ $path }” Tenon'da açık değil.
requested-unknown-revision = Bu repoda “{ $revision }” adında bir commit yok.
worktree-band = Bağlı worktree · ana repo: { $repo }
worktree-band-open-main = Ana repoya geç
worktree-band-all = Tüm worktree'ler

## First start

welcome-first-title = Tenon'a hoş geldiniz
welcome-first-lead = Ayak uyduran git istemcisi: her değişiklik yapıldığı anda görünür.
welcome-first-open = Repo aç
welcome-first-open-hint = Bu bilgisayarda zaten repo olan bir klasör.
welcome-first-clone = Repo clone'la
welcome-first-clone-hint = GitHub, GitLab ya da herhangi bir git sunucusundan indirin.
welcome-first-wsl = WSL'de repo aç
welcome-first-wsl-hint = Tenon onu Linux'un içinden okur; Windows'taki kadar hızlıdır.
welcome-first-skip = Şimdilik geç
welcome-step = Adım { $step } / { $count }
welcome-identity-title = Commit'leri kim atıyor?
welcome-identity-lead = Git her commit'e bir ad ve bir e-posta yazar. Tenon bunları genel git ayarlarınıza kaydeder.
welcome-identity-name = Ad
welcome-identity-name-placeholder = Adınız
welcome-identity-email = E-posta
welcome-identity-email-placeholder = siz@example.com
welcome-identity-later = Bunları istediğiniz zaman Tercihler'den değiştirebilirsiniz.
welcome-identity-preview = Commit'leriniz böyle görünecek
welcome-identity-subject = İlk commit'iniz
welcome-identity-now = az önce
welcome-continue = Devam
welcome-back = Geri
start-empty-title = İlk reponuzu açın
start-empty-lead = Siz çalışırken Tenon onu güncel tutar. Yenilemeye gerek yok.
start-empty-clone = Clone
start-empty-clone-hint = Bir git sunucusundan repo indirin.
start-empty-create = Oluştur
start-empty-create-hint = Bir klasörde yeni bir repo başlatın.
start-empty-add = Var olanı ekle
start-empty-add-hint = Zaten repo olan bir klasörü açın.
start-empty-drop = Ya da pencereye bir klasör bırakın.

## Merge dialog

merge-title = '{ $head }' branch'ine merge et
merge-hint = Bir branch'i, tag'i ya da commit'i geçerli branch'e getirir.
merge-ok = Merge et
merge-what = Merge edilecek
merge-pick = Bir branch, tag ya da commit seçin
merge-search = Ara
merge-mode = Yöntem
merge-mode-fast-forward = İleri sar
merge-mode-fast-forward-description = Branch'in kendine ait commit'i yoksa branch'i ileri taşır, varsa bir merge commit oluşturur.
merge-mode-merge-commit = Merge commit
merge-mode-merge-commit-description = Branch ileri taşınabilse bile her zaman bir merge commit oluşturur.
merge-mode-ff-only = Yalnızca ileri sar
merge-mode-ff-only-description = Branch'i yalnızca ileri taşır, iki tarafta da yeni commit varsa durur.
merge-mode-ff-only-impossible = İki tarafta da kendine ait commit var, bu yüzden ileri sarılamaz.
merge-mode-squash = Squash
merge-mode-squash-description = Tüm değişiklikleri, merge edilen branch'e bağlanmayan tek bir commit olarak getirir.
merge-message = Commit mesajı
merge-message-squash = Boş bırakılırsa git squash edilen commit'leri listeler
merge-commit-now = Şimdi commit et
merge-log = Merge edilen commit'lerin özetlerini ekle (--log)
merge-preview-loading = Merge'ün ne yapacağı denetleniyor…
merge-preview-failed = Merge'ün ne yapacağı denetlenemedi.
merge-preview-up-to-date = Zaten güncel: merge edilecek bir şey yok.
merge-preview-unrelated = İki geçmişin ortak commit'i yok, bu yüzden merge edilemez.
merge-preview-fast-forward = İleri sarılır · { $commits ->
    [one] { $commits } commit
   *[other] { $commits } commit
} · { $files ->
    [one] { $files } dosya
   *[other] { $files } dosya
}
merge-preview-clean = Çakışmadan merge edilir · { $commits ->
    [one] { $commits } commit
   *[other] { $commits } commit
} · { $files ->
    [one] { $files } dosya
   *[other] { $files } dosya
}
merge-preview-conflicting = Çakışma var · { $commits ->
    [one] { $commits } commit
   *[other] { $commits } commit
} · { $files ->
    [one] { $files } dosya
   *[other] { $files } dosya
}
merge-preview-counts = { $commits ->
    [one] { $commits } commit
   *[other] { $commits } commit
} · { $files ->
    [one] { $files } dosya
   *[other] { $files } dosya
}
merge-preview-conflict-files = { $count ->
    [one] Bu dosyada çakışma olacak
   *[other] Bu { $count } dosyada çakışma olacak
}

## Status bar

status-never-fetched = Hiç fetch edilmedi
status-to-push = { $count } push edilecek
status-to-pull = { $count } pull edilecek
status-changes = { $count ->
   *[other] { $count } commit edilmemiş değişiklik
}

# History: search filter chips
history-filter-author = Yazar
history-filter-author-value = Yazar: { $value }
history-filter-author-more = Yazar: { $value } +{ $count }
history-filter-branch = Dal
history-filter-branch-value = Dal: { $value }
history-filter-time = Zaman
history-filter-time-value = Zaman: { $value }
history-filter-type = Dosya türü
history-filter-type-value = Dosya türü: { $value }
history-filter-path = Yol
history-filter-path-value = Yol: { $value }
history-filter-match-message = Eşleşme: mesaj
history-filter-match-diff = Eşleşme: diff
history-filter-clear = Bu filtreyi kaldır
history-author-placeholder = Yazar ara
history-author-none = Yazar bulunamadı
# The strip of top authors over the commit list. $count in -more is already formatted
# with digit grouping; $count in -chip is a plain number.
history-authors-loading = Yazarlar sayılıyor…
history-authors-more = +{ $count } yazar daha…
history-authors-more-tooltip = Tüm yazarlar, aramayla
history-author-chip = { $name }, { $count } commit
history-author-chip-tooltip = { $name } <{ $email }>
history-authors-hide = Öne çıkan yazarları gizle
history-authors-show = Commit listesinin üstünde öne çıkan yazarlar
# Put between groups of three digits in large counts (18.539).
number-group-separator = .
history-branch-all = Tüm dallar
history-time-any = Her zaman
history-time-week = Son 7 gün
history-time-month = Son 30 gün
history-time-quarter = Son 90 gün
history-time-year = Son yıl
history-type-placeholder = Bir uzantı yazıp Enter'a basın
history-path-placeholder = Klasör veya dosya, örneğin src/ui
history-path-hint = Uygulamak için Enter'a basın. Dosyada yeniden adlandırmaları izler.
history-match-message = Mesaj, yazar veya SHA
history-match-diff = Diff'teki değişiklikler
history-match-diff-hint = Metni ekleyen veya kaldıran commit'leri bulur. Büyük geçmişlerde daha yavaştır.
history-result = { $count ->
   *[other] { $shown } commit · { $ms } ms
}
history-result-more = { $shown }+ commit · { $ms } ms
history-order-date = Önce en yeni
history-order-topological = Dallar bir arada
# History's commit list while the log is read in the background. $loaded, $total,
# $matches, $walked and $shown are numbers already written with thousands separators;
# $count is the plain number, for plurals.
history-walk-title = Geçmiş okunuyor
history-walk-title-search = Geçmişte aranıyor
history-walk-newest = { $total } commit'in en yeni { $loaded } tanesi geldi
history-walk-newest-uncounted = En yeni { $loaded } commit geldi
history-walk-matches = { $count ->
    [one] Bir eşleşme bulundu · { $total } commit'in { $walked } tanesi tarandı
   *[other] { $matches } eşleşme bulundu · { $total } commit'in { $walked } tanesi tarandı
}
history-walk-matches-uncounted = { $count ->
    [one] Bir eşleşme bulundu · { $walked } commit tarandı
   *[other] { $matches } eşleşme bulundu · { $walked } commit tarandı
}
history-walk-percent = %{ $percent }
history-walk-view-tasks = Görevleri göster
history-footer-walking = { $count ->
    [one] Bir commit yüklendi · okuma sürüyor…
   *[other] { $shown } commit yüklendi · okuma sürüyor…
}
history-footer-searching = { $count ->
    [one] Şimdilik bir eşleşme · arama sürüyor…
   *[other] Şimdilik { $shown } eşleşme · arama sürüyor…
}
history-footer-done = { $count ->
    [one] Bir commit
   *[other] { $shown } commit
}
history-footer-matches = { $count ->
    [one] Bir eşleşen commit
   *[other] { $shown } eşleşen commit
}

# A commit's hover card in History
card-when = { $date } { $offset } · { $age }

## Start sayfası satırları
start-chip-changes = { $count ->
   *[other] { $count } değişiklik
}
start-chip-in-sync = Güncel
start-chip-in-tab = Sekmede

## Komut paleti: bölümler ve önekler
palette-actions = Eylemler
palette-go-to = Şuraya git
palette-commits = Commit'ler
palette-authors = Yazarlar
palette-files = Değişen dosyalar
palette-branch-current = Geçerli
palette-commit-detail = { $id } · { $author }
palette-author-detail = { $email } · { $count } commit
palette-hint-prefixes = > komutlar · b: dallar · t: tag'ler · # commit'ler · @ yazarlar · / dosyalar
# "Bisect: Bisect'i durdur" gibi, alt menüdeki bir komut.
palette-submenu-command = { $menu }: { $command }
# Açık olan bir menü komutunun yanında.
palette-toggle-on = Açık
# Palete yazılan ya da yapıştırılan yol.
palette-open-path = Bu klasörü aç

## Yardım > Klavye kısayolları
shortcuts-title = Klavye kısayolları
shortcuts-general = Her yerde
shortcuts-files = Yerel Değişiklikler'deki dosya listeleri
shortcuts-commit = Commit kutusu
shortcuts-diff = Yerel Değişiklikler'deki diff
shortcuts-history = Geçmiş
shortcuts-start = Başlangıç sayfası
shortcuts-commit-run = Commit'le
shortcuts-commit-write = Mesajı yapay zekâyla yaz
shortcuts-stage-files = Seçili dosyaları stage'le ya da stage'den çıkar
shortcuts-discard-files = Stage'lenmemiş seçili dosyaları at
shortcuts-stage-lines = Seçili satırları stage'le ya da stage'den çıkar
shortcuts-stage-hunk = Hunk'ı stage'le ya da stage'den çıkar
shortcuts-discard-lines = Seçili satırları at
shortcuts-discard-hunk = Hunk'ı at
shortcuts-history-search = Commit'lerde ara
shortcuts-start-open = Seçili repoyu aç
shortcuts-start-rename = Yeniden adlandır
shortcuts-start-remove = Listeden kaldır

# The References view
references-view = Referanslar
references-filter-placeholder = Referansları süz
references-col-name = Ad
references-col-tracking = Takip
references-col-branch = Branch
references-col-message = Son commit
references-col-stash-message = Mesaj
references-col-author = Yazar
references-col-time = Tarih
references-col-sha = SHA
references-upstream-gone = yok
references-empty = Henüz burada bir şey yok.
references-no-match = Süzgece uyan bir şey yok.
references-delete-merged = Birleşmiş branch'leri sil ({ $count })
references-delete-merged-title = Birleşmiş branch'leri sil
references-delete-merged-description =
    { $count ->
        [one] Bu branch silinsin mi? Zaten geçerli branch'e birleşmiş.
       *[other] Bu { $count } branch silinsin mi? Hepsi zaten geçerli branch'e birleşmiş.
    }
references-delete-merged-list = Branch'ler
references-delete-merged-ok = Sil
references-deleted-merged =
    { $count ->
        [one] { $count } branch silindi
       *[other] { $count } branch silindi
    }
references-prune = Eskimiş worktree'leri temizle ({ $count })
references-prune-title = Eskimiş worktree'leri temizle
references-prune-description =
    { $count ->
        [one] Bu worktree unutulsun mu? Klasörü yok; diskte hiçbir şeye dokunulmaz.
       *[other] Bu { $count } worktree unutulsun mu? Klasörleri yok; diskte hiçbir şeye dokunulmaz.
    }
references-prune-list = Worktree'ler
references-prune-ok = Temizle

start-nav-all = Tüm repolar
start-nav-groups = Gruplar
start-nav-folders = Kaynak klasörler
start-nav-new = Yeni
start-nav-clone = Clone…
start-nav-open = Klasör aç…
start-nav-init = Yeni repo…
start-sort-recent = Son açılanlar önce
start-sort-name = Ada göre
start-filter-placeholder = Repoları filtrele
start-rescan = Yeniden tara
start-back = Repolar
start-show-details = Özet ve istatistikler
start-open-named = { $name } reposunu aç
start-no-matches = Filtreye uyan repo yok.

## The rail at the left of a repository
rail-label = Görünümler
rail-changes = Değişiklik
rail-changes-tooltip = Yerel Değişiklikler (Ctrl+1)
rail-changes-tooltip-macos = Yerel Değişiklikler (⌘1)
rail-history = Geçmiş
rail-history-tooltip = Tüm Commit'ler (Ctrl+2)
rail-history-tooltip-macos = Tüm Commit'ler (⌘2)
rail-references = Ref'ler
rail-references-tooltip = Referanslar (Ctrl+3)
rail-references-tooltip-macos = Referanslar (⌘3)
rail-worktrees = Worktree
rail-worktrees-tooltip = Worktree'lere genel bakış
rail-terminal = Terminal

## The toolbar's branch picker and sync buttons
header-branch-tooltip = Branch değiştir ya da oluştur
## Araç çubuğundaki branch seçici
branch-picker-placeholder = Branch bul ya da oluştur…
branch-picker-recent = Son kullanılanlar
branch-picker-all = Tüm branch'ler
branch-picker-local = Branch'ler
branch-picker-remote = Uzak branch'ler
branch-picker-new = Yeni branch
branch-picker-create = “{ $name }” oluştur
# Ardından: yeni branch'in başladığı yer.
branch-picker-from = başlangıç: { $start }
branch-picker-empty = Eşleşen branch yok ve bu, yeni bir branch için geçerli bir ad değil.
branch-picker-hidden = { $count ->
    [one] { $count } branch daha var; bulmak için yazın
   *[other] { $count } branch daha var; bulmak için yazın
}
header-fetch-tooltip = Uzak repolardaki yeni commit'leri getir
header-add-remote-tooltip = Bu reponun henüz bir remote'u yok. Pull ve push için bir tane ekleyin.
header-pull-tooltip = { $count ->
        [0] Mevcut branch'e pull et
       *[other] Mevcut branch'e { $count } commit pull et
    }
header-force-push-tooltip = { $count ->
       *[other] Bu branch'in geçmişini yeniden yazdınız. Yerine yenileri konacak eski commit sayısı: { $count } ({ $upstream })
    }
header-push-tooltip = { $count ->
        [0] Branch'leri push et
       *[other] { $count } commit'i ya da başka branch'leri push et
    }

## Pinned tabs and tabs that could not open
tab-menu-pin = Sekmeyi sabitle
tab-menu-unpin = Sabitlemeyi kaldır
tab-menu-compact = Sekmeyi küçült
tab-menu-expand = Sekme adını göster
tab-menu-close-unopened = Açılamayan sekmeleri kapat

## Language model providers and their failures
ai-provider-anthropic = Claude API
ai-provider-openai-compatible = OpenAI uyumlu sunucu
ai-provider-claude-code = Claude Code
ai-provider-codex = Codex
ai-provider-gemini-cli = Gemini CLI
error-ai-no-key = { $provider } için API anahtarı girilmemiş.
error-ai-keychain = API anahtarını okumak ya da saklamak için sistemin anahtar zinciri kullanılamıyor.
error-ai-auth-rejected = { $provider } API anahtarını kabul etmedi.
error-ai-forbidden = { $provider } isteği reddetti: { $message }
error-ai-rate-limited-for = { $provider } istekleri sınırlıyor. { $seconds } sn sonra yeniden deneyin.
error-ai-rate-limited = { $provider } istekleri sınırlıyor. Biraz sonra yeniden deneyin.
error-ai-quota = { $provider } hesabının kredisi bitti ya da harcama sınırına ulaştı.
error-ai-model-not-found = { $provider } şu modeli sunmuyor: { $model }
error-ai-context-too-large = Değişiklikler model için fazla büyük. Bağlam bütçesini düşürün ya da daha az dosyayı birlikte commit'leyin.
error-ai-overloaded = { $provider } aşırı yüklü. Biraz sonra yeniden deneyin.
error-ai-server-error = { $provider } bir sunucu hatası verdi ({ $status }).
error-ai-request-rejected = { $provider } isteği reddetti ({ $status }): { $message }
error-ai-unreachable = { $host } adresine ulaşılamıyor. Yerel bir sunucuysa çalıştığından emin olun.
error-ai-tls = { $host } ile güvenli bağlantı kurulamadı.
error-ai-timed-out = { $provider } yanıt vermeyi bıraktı.
error-ai-refused = Model yanıt vermeyi reddetti.
error-ai-invalid-response = { $provider } yanıtı okunamadı.
error-ai-empty-response = Model boş bir yanıt verdi.
error-ai-cli-missing = { $program } bulunamadı.
error-ai-cli-not-signed-in = { $program } oturum açmamış. Bir terminalde oturum açıp yeniden deneyin.
error-ai-cli-failed-code = { $program } başarısız oldu (çıkış kodu { $code }): { $message }
error-ai-cli-failed = { $program } başarısız oldu: { $message }

## AI commit messages: the footer and "What was sent"
ai-footer-model = { $provider }: { $model }
ai-footer-seconds = { $seconds } sn
ai-cost = ~${ $cost }
ai-footer-left-out = { $count ->
        [one] 1 dosya dışarıda bırakıldı
       *[other] { $count } dosya dışarıda bırakıldı
    }
ai-footer-masked = { $count ->
        [one] 1 değer maskelendi
       *[other] { $count } değer maskelendi
    }
ai-left-out-never-send-built-in = İçerik gönderilmedi: yerleşik gönderilmeyecekler listesindeki { $pattern } ile eşleşiyor
ai-left-out-never-send-user = İçerik gönderilmedi: gönderilmeyecek dosyalar için yazdığınız { $pattern } kalıbıyla eşleşiyor
ai-left-out-binary = İkili dosya: diff gönderilmedi
ai-left-out-lockfile = Kilit dosyası: diff gönderilmedi
ai-left-out-generated = Üretilmiş ya da küçültülmüş dosya: diff gönderilmedi
ai-left-out-truncated = Fazla büyük: diff'in yalnızca ilk { $lines } satırı gönderildi
ai-left-out-over-budget = Boyut sınırına sığmadı: yalnızca adı ve satır sayıları gönderildi
ai-masked-in-file = { $path }, satır { $line }
ai-masked-in-file-removed = { $path }, silinen satır { $line }
ai-masked-in-amended = Düzeltilen commit'in mesajı, satır { $line }
ai-masked-in-recent = Son commit mesajlarından { $number }. mesaj, satır { $line }
ai-secret-private-key = Özel anahtar
ai-secret-token = Bilinen biçimde bir token
ai-secret-assignment = Parola ya da gizli değer
ai-secret-high-entropy = Rastgele görünen değer
ai-sent-system = Sistem istemi
ai-sent-user = İstek
ai-sent-assistant = Önceki yanıt

## AI commit messages: the commit box
ai-button = Yapay zekâyla commit mesajı
ai-button-tooltip = Yapay zekâyla commit mesajı ({ $shortcut })
ai-write = Yaz
ai-more = Başka yazma yolları
ai-esc-stops = Esc durdurur
ai-chip-options = Başka seçenekler
ai-chip-rewrite = Bu deponun üslubuyla yeniden yaz
ai-shortcut = Ctrl+Shift+M
ai-shortcut-macos = ⌘⇧M
ai-stop = Durdur
ai-stop-tooltip = Yazmayı durdur ({ $shortcut })
ai-menu-candidates = Üç seçenek
ai-menu-shorter = Daha kısa
ai-menu-more-detail = Daha ayrıntılı
ai-menu-rephrase = Benimkini yeniden yaz
ai-menu-sent = Neler gönderildi
ai-menu-settings = Yapay zekâ ayarları…
ai-writing = Mesaj { $provider } ile yazılıyor…
ai-writing-candidates = { $provider } ile üç seçenek yazılıyor…
ai-stopped = Mesaj bitmeden durduruldu.
ai-undo = Geri al
ai-undo-tooltip = Kutudaki önceki metni geri getir
ai-footer-tooltip = Neler gönderildiğini göster
ai-candidates-title = Bir mesaj seçin
ai-candidates-close = Seçenekleri kapat
ai-failed-title = Commit mesajı yazılamadı
ai-nothing-staged-title = Stage'lenmiş değişiklik yok
ai-nothing-staged = Mesajın anlatacağı değişiklikleri stage'leyip yeniden deneyin.
ai-limit-title = Aylık yapay zekâ sınırı
ai-limit-warning = Bu ayın tahmini maliyeti { $spent }; sınırınız { $limit }.
commit-disabled-ai-running = Mesajın yazılmasını bekleyin ya da durdurun.
ai-blocked-setup-title = Yapay zekâyla commit mesajlarını ayarlayın
ai-blocked-disabled = Yapay zekâyla commit mesajları kapalı. Tercihler > Yapay zekâ bölümünden açın.
ai-blocked-no-provider = Mesajların nerede yazılacağını Tercihler > Yapay zekâ bölümünden seçin.
ai-blocked-no-model = Sunucunun modellerinden birini Tercihler > Yapay zekâ bölümünden seçin.
ai-blocked-repo-title = Bu repo için yapay zekâ kapalı
ai-blocked-repo-off = Tercihler > Yapay zekâ bölümünde bu repo için kapatıldı.
ai-blocked-remote = Remote adresi { $url }, Tercihler > Yapay zekâ bölümündeki { $pattern } kuralıyla eşleşiyor.

## AI commit messages: consent and "What was sent"
ai-consent-title = Değişiklikleriniz { $provider } servisine gönderilsin mi?
ai-destination-claude-api = API anahtarınızla Anthropic'in Claude API'sine gönderilir.
ai-destination-cli = Bu bilgisayardaki { $program } programına gönderilir; o da kendi oturumunuzla kendi servisine iletir.
ai-destination-local = Bu bilgisayardaki { $host } sunucusuna gönderilir.
ai-destination-server = { $host } sunucusuna gönderilir.
ai-consent-what = Tenon bir commit mesajı yazdırmak için şunları gönderir:
ai-consent-diff = Stage'lenmiş değişiklikler; gizli bilgiye benzeyen değerler maskelenmiş olarak
ai-consent-files = Stage'lenmiş dosyaların adları, içeriği gönderilmeyenler de dahil
ai-consent-history = Branch adı ve reponun son commit mesajları
ai-consent-instructions = Talimatlarınız ve izin verirseniz reponun talimat dosyaları
ai-consent-never = Takip edilmeyen ve stage'lenmemiş dosyalar asla gönderilmez. Her mesajdan sonra altındaki satır tam olarak neyin gönderildiğini gösterir. Tenon her sağlayıcı için bir kez sorar.
ai-consent-allow = İzin ver ve devam et
ai-sent-title = Neler gönderildi
ai-sent-fact-model = { $provider } ({ $model })
ai-sent-fact-tokens = ~{ $tokens } token
ai-sent-fact-characters = { $count ->
        [one] { $count } karakter
       *[other] { $count } karakter
    }
ai-sent-staged = { $count ->
        [one] Yalnızca stage'lenmiş değişiklikler gönderildi ({ $count } dosya).
       *[other] Yalnızca stage'lenmiş değişiklikler gönderildi ({ $count } dosya).
    }
ai-sent-staged-why = Takip edilmeyen ve stage'lenmemiş dosyalar asla gönderilmez.
ai-sent-none-left-out = Dışarıda bırakılan dosya yok.
ai-sent-left-out = { $count ->
        [one] { $count } dosya dışarıda bırakıldı ya da küçültüldü: { $kinds }.
       *[other] { $count } dosya dışarıda bırakıldı ya da küçültüldü: { $kinds }.
    }
ai-sent-left-out-why = Bu dosyaların diff'i isteğe ya hiç girmedi ya da yalnızca bir kısmı girdi.
ai-sent-no-secrets = Gizli bilgiye benzeyen bir değer bulunmadı.
ai-sent-no-secrets-why = Maskeleme her zaman açık.
ai-sent-masked = { $count ->
        [one] { $count } değer gönderilmeden önce maskelendi.
       *[other] { $count } değer gönderilmeden önce maskelendi.
    }
ai-sent-masked-why = Her biri istekte [masked: …] ile değiştirildi; gerçek değerler bilgisayarınızdan hiç çıkmadı.
ai-sent-show = Göster
ai-sent-kind-never-send = gönderilmeyecekler kuralı
ai-sent-kind-binary = ikili dosya
ai-sent-kind-lockfile = kilit dosyası
ai-sent-kind-generated = üretilmiş dosya
ai-sent-kind-truncated = sığması için kesildi
ai-sent-kind-over-budget = boyut sınırını aştı
ai-sent-request = İstek, gönderildiği sırayla
ai-sent-section-style = Repo stili
ai-sent-section-recent = Son mesajlar
ai-sent-section-repo-instructions = Repo talimatları
ai-sent-section-user-instructions = Talimatlarınız
ai-sent-section-diff = Stage'lenmiş diff
ai-sent-section-task = Görev
ai-sent-section-follow-up = Ek istek
ai-sent-section-left-out = Dışarıda bırakılanlar
ai-sent-section-masked = Maskelenenler
ai-sent-section-tokens = ~{ $tokens } token
ai-sent-section-not-sent = istekte yok
ai-sent-copy-section = Bu bölümü kopyala
ai-sent-copied = Kopyalandı
ai-sent-copied-characters = { $count ->
        [one] { $count } karakter panoya kopyalandı
       *[other] { $count } karakter panoya kopyalandı
    }
ai-sent-diff-cut = Diff sığması için kesildi.
ai-sent-diff-cut-why = { $limit } token sınırının ~{ $used } kadarı kullanıldı; sığmayanlar kesildi ya da Dışarıda bırakılanlar altında listelendi.
ai-sent-file-cut = Kesildi
ai-sent-lines-shown = { $total } satırın ilk { $shown } satırı gösteriliyor. Tamamı için bölümü kopyalayın.
ai-sent-no-diff-text = Diff metni gönderilmedi, yalnızca dosya adları ve satır sayıları gitti.
ai-sent-copy = İsteği kopyala

## Preferences > AI
preferences-tab-ai = Yapay zekâ
preferences-ai-enabled = Commit mesajlarını yapay zekâyla yaz
preferences-sync = Çekme ve getirme
preferences-tools = Komutlar ve barındırma
preferences-ai-where = Sağlayıcı
preferences-ai-choose = Bir sağlayıcı seçin
preferences-ai-privacy-cost = Gizlilik ve maliyet
preferences-ai-privacy-remotes = { $count ->
    [one] 1 remote kuralında kapalı
   *[other] { $count } remote kuralında kapalı
}
preferences-ai-state-needs-key = API anahtarı gerekiyor.
preferences-ai-state-ready = Hazır. Her istek anahtarınıza faturalanır.
preferences-ai-state-no-model = Henüz model seçilmedi.
preferences-ai-state-pick-one = { $count ->
    [one] Bağlandı. Sunucunun sunduğu modeli seçin.
   *[other] Bağlandı. Sunucunun sunduğu { $count } modelden birini seçin.
}
preferences-ai-state-connecting = Sunucuya bağlanılıyor…
preferences-ai-state-connected = { $count ->
    [one] Bağlandı. Sunucu 1 model sunuyor.
   *[other] Bağlandı. Sunucu { $count } model sunuyor.
}
preferences-ai-state-untested = Bağlantıyı denetlemek için modelleri yükleyin.
preferences-ai-instruction-files = Okunan talimat dosyaları
preferences-ai-repo-disabled = Yapay zekâ kapalı. Açın
preferences-ai-enabled-description = Bir sağlayıcı seçip değişikliklerinizin oraya gönderilmesine izin verene kadar hiçbir şey gönderilmez.
preferences-ai-show-button = Commit kutusundaki yapay zekâ düğmesi
preferences-ai-show-button-description = Ctrl+Shift+M her durumda bir mesaj yazar.
preferences-ai-show-button-description-macos = ⌘⇧M her durumda bir mesaj yazar.
preferences-ai-provider = Sağlayıcı
preferences-ai-detecting = Bu bilgisayarda Claude Code, Codex ve Gemini CLI aranıyor…
preferences-ai-cli-found = Bulundu: { $path }
preferences-ai-cli-found-version = Bulundu: { $path }, sürüm { $version }
preferences-ai-cli-missing = Artık bu bilgisayarda bulunamıyor
preferences-ai-cli-not-found = Bu bilgisayarda bulunamadı: { $names }
preferences-ai-claude-api = Claude API anahtarı
preferences-ai-claude-api-detail = Claude Console'dan aldığınız kendi anahtarınız; istek başına ücretlendirilir
preferences-ai-openai = OpenAI uyumlu ya da yerel sunucu
preferences-ai-openai-detail = OpenAI, OpenRouter ya da bu bilgisayardaki Ollama, LM Studio, llama.cpp gibi bir sunucu
preferences-ai-cli-sign-in-description = Tenon, { $program } programını kurduğunuz ve oturum açtığınız haliyle çalıştırır; kimlik bilgilerini asla okumaz. Program boş bir klasörde, araçsız çalışır ve yalnızca Tenon'un gönderdiğini görür.
preferences-ai-model = Model
preferences-ai-model-cli = Boş bırakılırsa { $model }. { $program } programına model olarak verilir.
preferences-ai-model-api = Boş bırakılırsa { $model }; mesaj başına { $cost }.
preferences-ai-model-default = Boş bırakılırsa { $model }.
preferences-ai-model-openai = Sunucunun sunduğu modelleri yükleyip birini seçin.
preferences-ai-load-models = Modelleri yükle
preferences-ai-pick-model = Bir model seçin
preferences-ai-models-first = Önce sunucunun modellerini yükleyin
preferences-ai-models-none = Sunucu hiç model listelemiyor
preferences-ai-server = Sunucu
preferences-ai-server-description = Adresi; /v1 ile biter.
preferences-ai-presets = Hazır ayarlar
preferences-ai-key = API anahtarı
preferences-ai-key-optional = API anahtarı (isteğe bağlı)
preferences-ai-key-placeholder = Bir anahtar yapıştırın
preferences-ai-key-save = Anahtarı kaydet
preferences-ai-key-remove = Anahtarı kaldır
preferences-ai-key-checking = Sistemin anahtar zinciri kontrol ediliyor…
preferences-ai-key-missing = Kayıtlı anahtar yok. Anahtar Tenon'un ayarlarında değil, sistemin anahtar zincirinde saklanır.
preferences-ai-key-stored = Sistemin anahtar zincirinde kayıtlı bir anahtar var.
preferences-ai-key-environment = Anahtar { $name } ortam değişkeninden geliyor.
preferences-ai-consent = Değişikliklerin gönderilmesi
preferences-ai-consent-given = Değişikliklerin buraya gönderilmesine izin verdiniz.
preferences-ai-consent-ask = Tenon ilk istekten önce sorar.
preferences-ai-consent-revoke = İzni geri al
preferences-ai-privacy = Gizlilik
preferences-ai-staged-only = Yalnızca stage'lenmiş değişiklikler gönderilir
preferences-ai-staged-only-description = Takip edilmeyen ve stage'lenmemiş dosyalar asla gönderilmez, adları bile.
preferences-ai-masking = Gizli bilgiler her zaman maskelenir
preferences-ai-masking-description = Özel anahtarlar, bilinen biçimdeki token'lar, parola ve gizli değerler ile uzun, rastgele görünen dizgiler gönderilmeden önce [masked: …] ile değiştirilir. Bu iş kalıplarla yapılır; önemli olduğunda neyin gönderildiğine bakın.
preferences-ai-never-send-built-in = Asla gönderilmeyenler: yerleşik liste
preferences-ai-never-send-built-in-description = Bunlarla eşleşen dosyaların adı geçer ama içeriği asla gönderilmez. İstisnalar: { $exceptions }.
preferences-ai-never-send = Asla gönderilmeyenler: sizin kalıplarınız
preferences-ai-never-send-description = Her satıra bir kalıp; .gitignore satırları gibi yazılır.
preferences-ai-never-send-placeholder = secrets/**
preferences-ai-names-only = Diff'i olmadan yalnızca adı geçenler
preferences-ai-names-only-description = Kilit dosyaları, üretilmiş ya da küçültülmüş dosyalar ve ikili dosyalar: model bunların değiştiğini öğrenir, nasıl değiştiğini değil.
preferences-ai-off-remotes = Şu remote'larda kapalı
preferences-ai-off-remotes-description = Her satıra bir tane. Adresi bu metni içeren remote eşleşir; * herhangi bir metin yerine geçer.
preferences-ai-off-remotes-placeholder = git.example.com
preferences-ai-instructions = Talimatlar
preferences-ai-instructions-global = Bütün repolar için
preferences-ai-instructions-global-description = Her istekle gönderilir ve reponun kendi dosyalarından önce gelir.
preferences-ai-instructions-placeholder = Mesajı İngilizce yaz.
preferences-ai-repo-files = Reponun talimat dosyalarını oku
preferences-ai-repo-files-description = Örneğin .github/commit-instructions.md. Tümü Gizlilik sayfasında listelenir.
preferences-ai-this-repo = Bu repo: { $name }
preferences-ai-repo-on = Bu repoda yapay zekâyı kullan
preferences-ai-instructions-repo = Bu reponun talimatları
preferences-ai-instructions-repo-description = Bütün repolar için olanlardan sonra eklenir.
preferences-ai-assisted-by = Assisted-by satırı
preferences-ai-assisted-by-description = Mesajları "Assisted-by: Claude Code:haiku" gibi bir satırla bitirir.
preferences-ai-limit = Aylık sınır (USD)
preferences-ai-limit-description = Sınırın %80'inde uyarır; istekler hiçbir zaman engellenmez.
preferences-ai-limit-placeholder = Yok
preferences-ai-usage-none = Henüz istek yok.
preferences-ai-usage = { $requests } istek için { $cost } (bilinen fiyatı olmayan { $unpriced } istek).
preferences-ai-prices = Claude API'nin { $date } tarihli liste fiyatlarından tahmin edilir; CLI abonelikleri ve diğer sunucular için maliyet gösterilmez.

# Preferences: search, restart strip, counts and the repository tab
preferences-search = Ayarlarda ara
preferences-search-show = Göster
preferences-search-none = “{ $query }” ile eşleşen ayar yok.
preferences-language-pending = Tenon yeniden başlayınca dil değişir: { $language }.
preferences-language-pending-system = Tenon yeniden başlayınca sistem diline geçer.
preferences-restart-to = Tenon yeniden başlayınca dil değişir: { $language }. Açık sekmeler geri gelir.
preferences-restart-system = Tenon yeniden başlayınca sistem diline geçer. Açık sekmeler geri gelir.
preferences-restart-now = Şimdi yeniden başlat
preferences-restart-failed = Tenon yeniden başlatılamadı. Dili değiştirmek için kapatıp yeniden açın.
preferences-layout = Yerleşim
preferences-history = Geçmiş
preferences-nav-repository = Bu repo
preferences-applies-at-once = Değişiklikler hemen uygulanır
preferences-search-results = Arama sonuçları
preferences-folders-count = { $count ->
        [0] Yok
       *[other] { $count } klasör
    }
preferences-code-font-smaller = Kod yazı tipini küçült
preferences-code-font-larger = Kod yazı tipini büyüt
preferences-identity-repo-link = Yalnızca { $name } için ayarla
preferences-commands-count = { $count ->
        [0] Yok
       *[other] { $count } komut
    }
preferences-hosting-count = { $count ->
        [0] Yok
       *[other] { $count } sunucu
    }
preferences-commands-summary = Komut paletinden çalıştırdığınız git komutları.
preferences-hosting-summary = Tarayıcıda aç ve pull request'ler için kendi sunucularınız.
preferences-hosting-empty = Henüz sunucu yok.
preferences-repo-hint = Yalnızca bu repo için. Diğer sekmelerdeki ayarların önüne geçer.
preferences-repo-identity = Kimlik
preferences-repo-git-config = Git yapılandırması
preferences-repo-config-count = { $count ->
        [0] Yok
       *[other] { $count } giriş
    }
preferences-ai-how = Commit mesajları
preferences-ai-privacy-summary = Yalnızca stage'lenmiş değişiklikler, gizli bilgiler maskeli, { $count } kalıp asla gönderilmez.
preferences-ai-lines-count = { $count ->
        [0] Yok
       *[other] { $count } satır
    }
preferences-ai-always = Her zaman
preferences-ai-look-again = Yeniden ara
preferences-ai-found = Bulundu

image-swipe-position = Kaydırma konumu
image-opacity = Yeni sürümün saydamlığı
palette-empty = Eşleşme yok
palette-loading = Commit'ler yükleniyor…
rebase-drag = Sürüklemek için tut
header-sync-more = Diğer eşitleme işlemleri
preferences-views = Görünüm değiştirici
preferences-views-hint = Yerel Değişiklikler, Geçmiş ve Referanslar arasında nereden geçileceği.
preferences-views-toolbar = Araç çubuğu
preferences-views-sidebar = Kenar çubuğu
preferences-views-rail = Ray

## The notification stack
toasts-count = { $count } bildirim
toasts-show-all = Tümünü göster
toasts-clear-all = Tümünü temizle
toasts-collapse = Daralt
