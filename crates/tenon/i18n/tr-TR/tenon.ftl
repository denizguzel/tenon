# Tenon user interface strings: Turkish.
#
# Must define exactly the messages of en-US/tenon.ftl with the same variables.
# Keep variables free of suffixes: write "Dal: { $branch }", not "{ $branch } dalında".

app-name = Tenon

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
change-conflicted = Çakışma var
change-intent-to-add = Eklenecek olarak işaretli

## Errors and warnings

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
error-git-not-found = git bulunamadı. git'i kurun ve PATH üzerinde olduğundan emin olun.
error-cancelled = İptal edildi.
error-not-found = Bulunamadı: { $what }
error-internal = Bir şeyler ters gitti. Aşağıdaki ayrıntılar yardımcı olabilir.
error-details = Ayrıntılar: { $detail }

## Window

open-placeholder = Repo yolu, ör. C:\src\proje veya \\wsl.localhost\Ubuntu\home\ben\proje
open-button = Aç
open-empty = Değişikliklerini görmek için bir repo açın.
open-in-progress = Repo açılıyor…

## Console view (until the window exists)

console-watching = İzlenen konum: { $path }. Çıkmak için Ctrl+C'ye basın.
console-usage = Kullanım: tenon --console REPO_YOLU
