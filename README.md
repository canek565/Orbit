<div align="center">
<img src="orbit.svg" width="108" alt="Orbit">

# Orbit Store

**Один каталог для приложений Linux**

**[↓ Скачать Orbit Store для Linux x86_64](https://github.com/canek565/Orbit/releases/latest/download/orbit-store)** · [Установка](#установка) · [Сообщить об ошибке](https://github.com/canek565/Orbit/issues)

Rust · GTK 4 · 20 тем · 10 языков интерфейса
</div>

### Запуск одним файлом

Скачайте **[orbit-store](https://github.com/canek565/Orbit/releases/latest/download/orbit-store)**. Откройте свойства файла и разрешите выполнение, затем запустите двойным щелчком. Для запуска из терминала в папке загрузок выполните:

```sh
chmod +x orbit-store
./orbit-store
```

Чтобы добавить приложение в меню «Служебные» вместе со значком, выполните `./orbit-store --install`. Установка действует для текущего пользователя и не требует sudo. Нужны GTK 4, glibc 2.39+ и curl. Для других систем смотрите [варианты установки](#установка).

![Главная страница Orbit Store](preview.png)

Найдите приложение, сравните источники и откройте скриншоты прямо в магазине. На главной собраны подборки программ и проекты [canek565](https://github.com/canek565) — Youtify, DriverRadar, izupro и vido. Платформа указана в описании. У vido есть отдельные выпуски для Linux и Windows.

## Установка DEB через Orbit

В разделе DEB нажмите «Найти и установить» рядом с файлом. Orbit читает поле Package из метаданных через dpkg-deb или bsdtar. На Arch проверяет локальную базу pacman и отправляет имя пакета и варианты названия в AUR. Содержимое файла не передаётся. В других системах используются APT, кэш DNF или Zypper в зависимости от доступности. Похожее название не гарантирует, что найдено именно нужное приложение. Перед установкой проверьте источник и версию.

Для AUR кнопка запускает проверку архива рецепта и установку через paru или yay. При отсутствии ClamAV программа предложит установить его и загрузить базы через терминал. При явных зависимостях от DKMS или модулей ядра Orbit не предлагает контейнер. Для остальных программ можно настроить Podman и Distrobox с последующей установкой в Debian 13. Установка через системный менеджер может потребовать подтверждения и пароля.

## Каталог и загрузки

Карточки проверяют до 100 последних выпусков GitHub и ищут файлы для Linux, Windows и macOS отдельно. Данные хранятся в памяти пять минут. Для обновления списка заново откройте карточку. Файлы загружаются в Orbit. Кнопка установки передаёт совместимый файл системному менеджеру для подтверждения.

В разделе «Обзор» список продолжается при прокрутке. Сортировка по популярности использует снимок статистики установок Flathub за месяц на момент сборки. Программы без статистики остаются в конце списка.

В нативной сборке библиотеки ZIP и DEB находятся в `~/Applications/ZIP` и `~/Applications/DEB`. AppImage хранятся в `~/Applications`. ZIP открываются в системном приложении без автоматического запуска кода. На Debian и Ubuntu DEB устанавливаются через APT. На других дистрибутивах используйте кнопку настройки Distrobox и Podman в разделе DEB. Откройте раздел заново после установки зависимостей. Для установки DEB создаётся контейнер Debian 13 с доступом к домашнему каталогу. Драйверы и другие системные компоненты хоста таким способом устанавливать нельзя. Эта функция доступна в нативном Orbit и требует поддержки контейнеров. Ссылки на GitHub ниже относятся к опубликованному выпуску 0.1.3.

## Как пользоваться

- **Обзор** — выберите категорию или начните вводить название. Orbit дополняет встроенную подборку из 24 программ локальными индексами Flathub и Arch AppStream. Число результатов зависит от компьютера.
- **Выбрать** — отметьте несколько приложений Flatpak и нажмите кнопку со счётчиком. Проверьте список в терминале перед установкой.
- **Карточка** — нажмите на скриншот, листайте стрелками и закройте просмотр клавишей Esc. Кнопка автора ведёт в профиль или на сайт проекта. У некоторых программ нет снимков.
- **GitHub и ZIP** — выберите готовый файл выпуска для вашей системы. ZIP с исходным кодом может требовать сборки. Для AppImage открывается страница разработчика.
- **Установлено** — программы из каталога, которые Orbit смог обнаружить. Установку и удаление Flatpak выполняет системный менеджер. Название дистрибутива Orbit берёт из os-release.
- **AppImage** показывает файлы в `~/Applications`. Добавьте локальный файл или укажите `владелец/проект` в поиске GitHub. Orbit проверяет заголовок файла и не запускает загрузки автоматически. Проверяйте источник и подпись перед открытием.
- **AUR** загружает индекс имён пакетов. Для установки нужны Arch или совместимый дистрибутив, paru либо yay, bsdtar и ClamAV. Установите `sudo pacman -S clamav` и обновите базы командой `sudo freshclam`, если их не обновляет служба. Нажмите «Проверить через ClamAV» в карточке. Проверка охватывает только архив рецепта на момент загрузки. Пакетный менеджер получает свою копию, которая может измениться. Зависимости, внешние файлы и итоговая программа не проверяются. Всегда изучайте PKGBUILD и скрипты. Команды массового обновления запускают менеджер напрямую.

![Категории и поиск](overview.png)

## Установка

Сборки выпуска рассчитаны на **x86_64**. Исполняемый файл и нативные пакеты требуют glibc 2.39 или новее, GTK 4, curl и поддержку SVG. При несовместимости библиотек используйте Flatpak или соберите проект на своей системе. Выпуск проверялся на CachyOS. Пакеты других систем пока экспериментальные.

| Система | Скачать | Команда из каталога загрузок |
| --- | --- | --- |
| CachyOS, Arch | [Пакет Arch](https://github.com/canek565/Orbit/releases/download/v0.1.3/orbit-store-0.1.3-1-x86_64.pkg.tar.zst) | `sudo pacman -U ./orbit-store-0.1.3-1-x86_64.pkg.tar.zst` |
| Ubuntu 24.04+, Debian 13+ | [DEB](https://github.com/canek565/Orbit/releases/download/v0.1.3/orbit-store_0.1.3_amd64.deb) | `sudo apt install ./orbit-store_0.1.3_amd64.deb` |
| Fedora, openSUSE и другие с Flatpak | [Flatpak](https://github.com/canek565/Orbit/releases/download/v0.1.3/Orbit-gnome51.flatpak) | `flatpak install --user ./Orbit-gnome51.flatpak` |
| Запуск без установки | [orbit-store](https://github.com/canek565/Orbit/releases/latest/download/orbit-store) | `chmod +x orbit-store && ./orbit-store` |

Для запуска установленной версии найдите Orbit Store в меню или выполните `orbit-store`. Для Flatpak используйте `flatpak run io.github.canek565.Orbit`. В песочнице кнопки команд копируют их в буфер обмена, а доступ к системному каталогу может быть ограничен. Пакет Flatpak распространяется через GitHub. Для сборки варианта AUR есть [PKGBUILD](PKGBUILD), выполните `makepkg -si` рядом с ним. В AUR и Flathub публикации пока нет.

### Установка по имени пакета

Ниже подключается сторонний репозиторий проекта. Проверяйте ключ перед добавлением. Для Arch доверие к ключу распространяется на весь набор ключей pacman. Если это нежелательно, используйте отдельный файл orbit-store.

Сначала скачайте открытый ключ и сверьте отпечаток с автором по независимому каналу.

```sh
curl -fL https://github.com/canek565/Orbit/releases/latest/download/orbit.asc -o orbit.asc
gpg --show-keys --fingerprint orbit.asc
```

Отпечаток выпуска 0.1.3 — `D052 2D23 449C 5344 C866 3F95 6854 EC5D 017A 6739`.

**Ubuntu и Debian**

```sh
sudo install -Dm644 orbit.asc /etc/apt/keyrings/orbit.asc
echo 'deb [arch=amd64 signed-by=/etc/apt/keyrings/orbit.asc] https://github.com/canek565/Orbit/releases/latest/download/ ./' | sudo tee /etc/apt/sources.list.d/orbit.list
sudo apt update
sudo apt install orbit-store
```

**CachyOS и Arch**

```sh
sudo pacman-key --add orbit.asc
sudo pacman-key --lsign-key D0522D23449C5344C8663F956854EC5D017A6739
```

Один раз добавьте в конец `/etc/pacman.conf` следующий блок.

```ini
[orbit]
SigLevel = Required
Server = https://github.com/canek565/Orbit/releases/latest/download
```

Обновите систему и установите пакет.

```sh
sudo pacman -Syu
sudo pacman -S orbit-store
```

## Настройки и обновления

![Выбор цветовой темы](themes.png)

В настройках выберите тему и язык. Доступны русский, английский, украинский, немецкий, французский, испанский, португальский, итальянский, польский и турецкий. Часть описаний и служебных сообщений остаётся на языке источника или на русском. Настройки хранятся в `~/.config/orbit-store`.

**Обновить приложение** проверяет GitHub Releases и предлагает скачать новую версию. Для установки из репозитория используйте пакетный менеджер. Файл orbit-store замените после закрытия программы. Не запускайте Orbit от root.

## Сборка из исходников

Понадобятся актуальный стабильный Rust с Cargo, компилятор C, pkg-config, заголовки GTK 4 и curl.

```sh
git clone https://github.com/canek565/Orbit.git
cd Orbit
cargo test --locked
cargo run --release --locked
```

На Ubuntu и Debian системные зависимости можно поставить через `sudo apt install build-essential pkg-config libgtk-4-dev librsvg2-common curl git`. Для Arch подойдёт `sudo pacman -S --needed base-devel gtk4 librsvg curl git rust`.

Каталог хранится в [catalog.txt](catalog.txt), переводы — в [languages.txt](languages.txt). Для загрузки значков, изображений и информации о выпусках Orbit обращается к Flathub и GitHub. Значки четырёх проектов canek565 встроены в программу.

## Установка Flatpak из GitHub

Для x86_64 используйте сборку GNOME 51. Если Flathub ещё не подключён, он понадобится для загрузки среды GNOME.

```sh
flatpak remote-add --user --if-not-exists flathub https://flathub.org/repo/flathub.flatpakrepo
curl -fLO https://github.com/canek565/Orbit/releases/download/v0.1.3/Orbit-gnome51.flatpak
curl -fLO https://github.com/canek565/Orbit/releases/download/v0.1.3/Orbit-gnome51.flatpak.sha256
sha256sum -c Orbit-gnome51.flatpak.sha256 && flatpak install --user ./Orbit-gnome51.flatpak
flatpak run io.github.canek565.Orbit
```

## Лицензия

Программный код Orbit Store распространяется по [GNU GPL версии 3](LICENSE) (GPL-3.0-only). Значки сторонних проектов и товарные знаки принадлежат их правообладателям. Код, документация и упаковка Orbit Store созданы с существенным участием ИИ.
