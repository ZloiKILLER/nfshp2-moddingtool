"""Russian for the window (hp2i18n): RU maps the English text in the code to its Russian; HELP is Help's text.

A template keeps its placeholders in the same order; "%.0s" takes an English plural ending ("s", "is", "them") and
shows nothing."""

RU = {
    # ---- the window's frame: sections, pages, side menu, head, status line --------------------------------------------
    "Cars": "Машины",
    "All cars": "Все машины",
    "Garage": "Гараж",
    "Textures": "Текстуры",
    "Physics": "Физика",
    "Car physics": "Физика машин",
    "Tracks": "Трассы",
    "Models": "Модели",
    "Texts & menus": "Тексты и меню",
    "Texts": "Тексты",
    "Menu screens": "Экраны меню",
    "Sound & movies": "Звук и видео",
    "Music": "Музыка",
    "Sounds": "Звуки",
    "Movies": "Ролики",
    "Tools": "Инструменты",
    "Underground car": "Машина из Underground",
    "Car stats": "Характеристики",
    "Disc image": "Образ диска",
    "All files": "Все файлы",
    "Changes & mods": "Правки и моды",
    "Changes": "Изменения",
    "Mod packages": "Мод-пакеты",
    "Collapse menu (Ctrl+B)": "Свернуть меню (Ctrl+B)",
    "Expand menu (Ctrl+B)": "Развернуть меню (Ctrl+B)",
    "Game": "Игра",
    "(none)": "(нет)",
    "Change…": "Папка…",
    "Reload": "Обновить",
    "Settings": "Настройки",
    "Help": "Справка",
    "About": "О программе",
    "  Search": "  Поиск",
    "Filter": "Фильтр",
    "Log ▴": "Лог ▴",
    "Log ▾": "Лог ▾",
    " · %d of %d": " · %d из %d",
    "%s%s · %d s": "%s%s · %d с",
    "● changed": "● изменено",
    "CHANGES": "ИЗМЕНЕНИЯ",
    "Save to game": "Сохранить в игру",
    "Discard changes": "Отменить изменения",
    "Restore original": "Вернуть оригинал",
    "Restore": "Вернуть",
    " · PS2 only, the port takes more": " · только PS2, порт вмещает больше",
    "   … and %d more": "   … и ещё %d",
    "PS2 only: the PC port lifts this limit.": "Только PS2: в порте для ПК этого предела нет.",

    # ---- Settings -------------------------------------------------------------------------------------------------------
    "THEME": "ТЕМА",
    "◐ System": "◐ Системная",
    "☀ Light": "☀ Светлая",
    "☾ Dark": "☾ Тёмная",
    "ACCENT COLOUR": "ЦВЕТ АКЦЕНТА",
    "Amber": "Янтарный",
    "Blue": "Синий",
    "Green": "Зелёный",
    "Red": "Красный",
    "Purple": "Фиолетовый",
    "Teal": "Бирюзовый",
    "UI SCALE": "МАСШТАБ",
    "This is the current scale.": "Это текущий масштаб.",
    "%d%% after a restart.": "%d%% после перезапуска.",
    "LANGUAGE": "ЯЗЫК",
    "This is the current language.": "Это текущий язык.",
    "%s after a restart.": "%s после перезапуска.",
    "Restart now": "Перезапустить",
    "GRAPHICS": "ГРАФИКА",
    "Basic": "Простая",
    "Advanced": "Как в игре",
    "Previews draw as the game does: its lighting, materials and reflections.":
        "Предпросмотр рисуется как в игре: её освещение, материалы и отражения.",
    "Previews use simple lighting.": "В предпросмотре простое освещение.",
    "LIMITS PS2": "ПРЕДЕЛЫ PS2",
    "On": "Вкл",
    "Off": "Выкл",
    "Check now": "Проверить",
    "Warns when the game's files pass the PS2's memory: picture sizes, sound memory, the jukebox, the cars' "
    "memory in a race.":
        "Предупреждает, когда файлы игры не помещаются в память PS2: размеры картинок, звуковая память, "
        "музыкальный автомат, память машин в гонке.",
    "For the PC port: no PS2 warnings. What passes the game's own limits is still refused.":
        "Для порта на ПК: без предупреждений PS2. То, что выходит за пределы самой игры, по-прежнему не принимается.",
    "Close": "Закрыть",
    "Restart": "Перезапуск",
    "%d unsaved change%s will be lost. Restart anyway?":
        "Несохранённые изменения пропадут (%d%.0s). Всё равно перезапустить?",

    # ---- Limits PS2 ----------------------------------------------------------------------------------------------------
    "check the PS2's limits": "проверка пределов PS2",
    "Limits PS2": "Пределы PS2",
    "Nothing is over the PS2's limits.": "Всё в пределах PS2.",
    "\n• … and %d more (in the log)": "\n• … и ещё %d (в логе)",
    "%s over the PS2's limits:\n\n%s%s\n\nTurn Limits PS2 off in Settings to work for the PC port without these "
    "warnings.":
        "%s за пределами PS2:\n\n%s%s\n\nВыключите «Пределы PS2» в настройках, чтобы работать для порта на ПК без "
        "этих предупреждений.",
    "These are": "Вот что",
    "Now": "Теперь",
    " (PS2 only; the port takes it)": " (только PS2; порт это вмещает)",
    "%s is %dx%d; the PS2's GS draws at most %d a side": "%s размером %dx%d; GS приставки PS2 рисует не больше %d по стороне",
    "%s (%dx%d, %d-bit) is over the game's texture memory for one picture (%d blocks)":
        "%s (%dx%d, %d бит) не помещается в текстурную память игры для одной картинки (%d блоков)",
    "engine bank of %d KB, a race's sound memory has room for %d KB (two players on the largest track)":
        "банк двигателя %d КБ, а в звуковой памяти гонки есть место для %d КБ (два игрока на самой большой трассе)",
    "grew by %d KB; the 2 MB of sound memory holds the disc's banks with little to spare":
        "вырос на %d КБ; в 2 МБ звуковой памяти банки с диска помещаются почти впритык",
    "%d genres; the game has room for %d": "жанров: %d; в игре место для %d",
    "%d tracks in %s; the game has room for %d a genre": "%d треков в жанре %s; в игре место для %d на жанр",
    "%d tracks; the game has room for %d in all": "треков: %d; в игре место для %d всего",
    "the car files grew by %.1f MB, a race has about %d MB free for all the cars (most: %s)":
        "файлы машин выросли на %.1f МБ, а в гонке на все машины свободно около %d МБ (больше всего: %s)",
    "not checked (%s)": "не проверено (%s)",
    "%.2f MB": "%.2f МБ",
    "%d KB": "%d КБ",
    "%s of %s%s": "%s из %s%s",
    "system": "система",
    "track %s": "трасса %s",
    "engine %s": "двигатель %s",
    "Sound memory": "Звуковая память",
    "largest track, two players on the two largest engines": "самая большая трасса, два игрока на двух самых больших двигателях",
    "Jukebox": "Музыкальный автомат",
    "tracks": "треков",
    "blocks": "блоков",
    "%d of %d genres, at most %d of %d in a genre": "жанров %d из %d, в жанре не больше %d из %d",
    "Car files grown": "Рост файлов машин",
    "a race's free memory, about": "свободная память гонки, примерно",
    "PS2 only: over the GS's %d a side": "только PS2: больше %d по стороне для GS",
    "sides up to %d": "стороны до %d",
    "largest %s %dx%d, %s": "самая большая %s %dx%d, %s",
    "Pictures of %s": "Картинки %s",
    "Pictures": "Картинки",
    "Menu pictures": "Картинки меню",

    # ---- the game folder -----------------------------------------------------------------------------------------------
    "Python is missing a package: %s\n\nInstall them with:\n\n    pip install numpy pillow":
        "В Python не хватает пакета: %s\n\nУстановите их командой:\n\n    pip install numpy pillow",
    "Select the game folder (the one with speed.exe)": "Выберите папку игры (ту, где speed.exe)",
    "Not a game folder": "Это не папка игры",
    "%s\n\nThe pages will be emptied, and the changes not saved yet are dropped:\n%s\n\nContinue?":
        "%s\n\nСтраницы будут очищены, а несохранённые изменения пропадут:\n%s\n\nПродолжить?",

    # ---- All cars ------------------------------------------------------------------------------------------------------
    "Select a texture to preview it": "Выберите текстуру для просмотра",
    "SKIN": "РАСКРАСКА",
    "MODEL": "МОДЕЛЬ",
    "Import OBJ…": "Импорт OBJ…",
    "Export OBJ…": "Экспорт OBJ…",
    "Export selected parts…": "Экспорт выбранных частей…",
    "Import replaces the parts whose names match objects in the OBJ; other parts are kept. You see a before/after "
    "preview before anything is saved.":
        "Импорт заменяет части, чьи имена совпадают с объектами в OBJ; остальные части остаются. До сохранения "
        "показывается вид до и после.",
    "MORE FOR THIS CAR": "ЕЩЁ ДЛЯ ЭТОЙ МАШИНЫ",
    "Engine sound": "Звук",
    "PART": "ЧАСТЬ",
    "TRIANGLES": "ТРЕУГОЛЬНИКИ",
    "STRIPS": "ПОЛОСЫ",
    "VERTICES": "ВЕРШИНЫ",
    "%s · car type %s · %d skins": "%s · тип машины %s · раскрасок: %d",
    "in the game": "в игре",
    "Export %s to": "Куда экспортировать %s",
    "OBJ for %s": "OBJ для %s",
    "after import": "после импорта",
    "Cancel": "Отмена",
    "Restore the original %s?": "Вернуть оригинальный %s?",
    "Export %s": "Экспорт %s",
    "Each part is saved to %s.obj (the file to edit and import back),\nand the assembled car to %s_whole.obj.":
        "Каждая часть сохраняется в %s.obj (этот файл правят и импортируют обратно),\nа собранная машина — в "
        "%s_whole.obj.",
    "Mesh only (UVs, normals, material names; no textures)": "Только сетка (UV, нормали, имена материалов; без текстур)",
    "With textures": "С текстурами",
    "Default skin (%d)": "Раскраска по умолчанию (%d)",
    "Selected skins:": "Выбранные раскраски:",
    "All skins (%d), one folder each": "Все раскраски (%d), каждая в своей папке",
    " (not in game)": " (нет в игре)",
    "Level of detail for the whole car": "Уровень детализации для всей машины",
    "Export…": "Экспорт…",
    "Export": "Экспорт",
    "Select at least one skin.": "Выберите хотя бы одну раскраску.",

    # ---- Textures ------------------------------------------------------------------------------------------------------
    "File": "Файл",
    "List": "Список",
    "Tiles": "Плитки",
    "PNGs are imported by name. A PNG of a different size resizes the texture.":
        "PNG импортируются по имени. PNG другого размера меняет размер текстуры.",
    "PREVIEW": "ПРОСМОТР",
    "Zoom…   (double-click)": "Увеличить…   (двойной щелчок)",
    "TEXTURES": "ТЕКСТУРЫ",
    "Import PNGs…": "Импорт PNG…",
    "Export selected…": "Экспорт выбранных…",
    "Export all…": "Экспорт всех…",
    "TEXTURE": "ТЕКСТУРА",
    "SIZE": "РАЗМЕР",
    "BITS": "БИТ",
    "shares another texture's pixels": "пиксели другой текстуры",
    "(shares another texture's pixels)": "(пиксели другой текстуры)",
    "(no pixels of its own)": "(своих пикселей нет)",
    "%s · %d x %d · %d bits": "%s · %d x %d · %d бит",
    "same as original": "как в оригинале",
    "changed (original: %d x %d) — Zoom shows both": "изменена (оригинал: %d x %d) — «Увеличить» покажет обе",
    "Export textures of %s to": "Куда экспортировать текстуры %s",
    "PNGs for %s": "PNG для %s",
    "  (too big for the game: skipped)": "  (слишком большая для игры: пропущена)",
    "  (over the PS2's 1024 a side)": "  (больше 1024 по стороне для PS2)",
    "Different size": "Другой размер",
    "%d picture%s not the size of %s texture:\n\n%s%s\n\nResize the texture%s to match?\n\nThe file grows by the new "
    "pixels. The game keeps the PS2's memory limits: a race has about 5 MB free for all the cars, so keep car textures "
    "only as large as you need. One texture can use up to 2048 blocks of texture memory: 1024 x 1024 at 16 colours, "
    "or 1024 x 512 at 256.\n\nNo skips these pictures.":
        "Картинок не того размера, что текстура: %d%.0s%.0s\n\n%s%s\n\nИзменить размер текстур%.0s под них?\n\n"
        "Файл вырастет на новые пиксели. В игре остаются пределы памяти PS2: в гонке на все машины свободно около "
        "5 МБ, поэтому делайте текстуры машин не больше, чем нужно. Одна текстура может занять до 2048 блоков "
        "текстурной памяти: 1024 x 1024 в 16 цветах или 1024 x 512 в 256.\n\n«Нет» пропускает эти картинки.",
    "Colours": "Цвета",
    "%d of them %s 16 colours (4-bit). Convert %s to 256 colours (8-bit)?\n\nA bigger picture keeps more detail with "
    "256 colours, but the pixels take twice the space. Any that would then exceed the game's texture memory stay at "
    "16.":
        "Из них в 16 цветах (4 бита): %d%.0s. Перевести их%.0s в 256 цветов (8 бит)?\n\nВ 256 цветах большая картинка "
        "сохраняет больше деталей, но пиксели занимают вдвое больше места. Те, что тогда не поместятся в текстурную "
        "память игры, останутся в 16 цветах.",

    # ---- Changes -------------------------------------------------------------------------------------------------------
    "model of %s": "модель %s",
    "car textures": "текстуры машин",
    "physics, car names, shared textures": "физика, названия машин, общие текстуры",
    "texts: %s": "тексты: %s",
    "menus": "меню",
    "bytes": "байт",
    "KB": "КБ",
    "MB": "МБ",
    "GB": "ГБ",
    "physics or texts of %s": "физика или тексты %s",
    "%d car types: %s": "типов машин: %d: %s",
    "%d lines": "строк: %d",
    "changed tracks in JUKEBOXM.JBC": "изменённые треки в JUKEBOXM.JBC",
    "replaced sounds in %s": "заменённые звуки в %s",
    "Clear history…": "Очистить историю…",
    "Refresh": "Обновить",
    "UNSAVED CHANGES": "НЕСОХРАНЁННЫЕ ИЗМЕНЕНИЯ",
    "Save all": "Сохранить всё",
    "SELECTED FILE": "ВЫБРАННЫЙ ФАЙЛ",
    "Select a file, or expand it to pick an earlier version.": "Выберите файл или раскройте его, чтобы выбрать прежнюю версию.",
    "Restore this version": "Вернуть эту версию",
    "Show in folder": "Показать в папке",
    "Every save keeps the version it replaces (the newest %d per file) and the original (.orig), so any save can be "
    "undone.":
        "Каждое сохранение хранит версию, которую заменяет (последние %d на файл), и оригинал (.orig), так что "
        "любое сохранение можно отменить.",
    "Restore all originals…": "Вернуть все оригиналы…",
    "DESCRIPTION": "ОПИСАНИЕ",
    "CHANGED": "ИЗМЕНЁН",
    "ORIGINAL": "ОРИГИНАЛ",
    "MOD": "МОД",
    "FILE": "ФАЙЛ",
    "   earlier: %s": "   прежняя: %s",
    "before a save": "до сохранения",
    "before a restore": "до возврата",
    "before a mod": "до мода",
    "before a mod was uninstalled": "до удаления мода",
    "%d file%s changed from the original": "Изменено файлов: %d%.0s",
    "All game files are original": "Все файлы игры оригинальные",
    "earlier versions kept: %s": "хранится прежних версий: %s",
    "Save": "Сохранить",
    "Open page": "Открыть страницу",
    "%s\nAn earlier version: Restore this version makes it the current file again (the current file is kept in its "
    "history).":
        "%s\nПрежняя версия: «Вернуть эту версию» снова сделает её текущей (текущий файл сохранится в истории).",
    "%s\n%s; %d earlier version%s kept.": "%s\n%s; прежних версий: %d%.0s.",
    "a game file": "файл игры",
    "Restore version": "Возврат версии",
    "Restore this earlier version of %s?\n\nThe current file is kept in its history.":
        "Вернуть эту прежнюю версию %s?\n\nТекущий файл сохранится в истории.",
    "Restore the original %s?\n\nThe current file is kept in its history.":
        "Вернуть оригинальный %s?\n\nТекущий файл сохранится в истории.",
    "Restore all originals": "Возврат всех оригиналов",
    "Restore the originals of all %d changed files?\n\nEach current file is kept in its history, so this can be "
    "undone file by file.":
        "Вернуть оригиналы всех изменённых файлов (%d)?\n\nКаждый текущий файл сохранится в истории, так что это "
        "можно отменить пофайлово.",
    "Clear history": "Очистка истории",
    "Delete the %s of earlier versions kept in %s?\n\nThe originals (.orig) are kept.":
        "Удалить прежние версии (%s), хранящиеся в %s?\n\nОригиналы (.orig) останутся.",
    "Share your changes as one .hp2mod file. Installing a package keeps what it replaces, so it can be uninstalled "
    "later.":
        "Поделитесь изменениями одним файлом .hp2mod. Установка пакета сохраняет то, что он заменяет, так что его "
        "можно потом удалить.",
    "CREATE A PACKAGE": "СОЗДАТЬ ПАКЕТ",
    "Name": "Название",
    "Author": "Автор",
    "Version": "Версия",
    "Description": "Описание",
    "Files (click a row to include or exclude it)": "Файлы (щелчок по строке включает или исключает её)",
    "INCLUDED": "ВКЛЮЧЁН",
    "Save package…": "Сохранить пакет…",
    "INSTALLED PACKAGES": "УСТАНОВЛЕННЫЕ ПАКЕТЫ",
    "Install package…": "Установить пакет…",
    "NAME": "НАЗВАНИЕ",
    "VERSION": "ВЕРСИЯ",
    "AUTHOR": "АВТОР",
    "FILES": "ФАЙЛЫ",
    "INSTALLED": "УСТАНОВЛЕН",
    "Uninstall package…": "Удалить пакет…",
    "Uninstalling a package restores what it replaced: the originals, or the versions that were there before.":
        "Удаление пакета возвращает то, что он заменил: оригиналы или версии, которые были до него.",
    "Package": "Пакет",
    "No files to include: change something in the game first, or include a file from the list.":
        "Нет файлов для пакета: сначала измените что-нибудь в игре или включите файл из списка.",
    "Enter a package name.": "Введите название пакета.",
    "Save package": "Сохранение пакета",
    "Install": "Установка",
    "  by ": "  автор: ",
    "\n… and %d more": "\n… и ещё %d",
    "\n\n%d file%s already changed (by you or another mod): the package replaces %s, and uninstalling it brings back "
    "the current version.":
        "\n\nУже изменено файлов (вами или другим модом): %d%.0s. Пакет заменит их%.0s, а его удаление вернёт текущие "
        "версии.",
    "Install package": "Установка пакета",
    "\n\nInstall it?": "\n\nУстановить?",
    "over a change": "поверх изменения",
    "over the original": "поверх оригинала",
    "Uninstall %s? Its %d files go back to what they were before.": "Удалить %s? Его файлы (%d) вернутся к прежнему виду.",
    "\n\nChanged since it was installed (by you or a later mod): %s. Those changes are undone too (they stay in the "
    "files' history).":
        "\n\nИзменено после установки (вами или более поздним модом): %s. Эти изменения тоже отменятся (они "
        "останутся в истории файлов).",
    "Uninstall package": "Удаление пакета",

    # ---- Underground car -----------------------------------------------------------------------------------------------
    "Power, bhp": "Мощность, л.с.",
    "0-60 mph, s": "0-60 миль/ч, с",
    "Top speed, mph": "Макс. скорость, миль/ч",
    "Change folder…": "Сменить папку…",
    "REPLACES": "ЗАМЕНЯЕТ",
    "COPY": "ПЕРЕНЕСТИ",
    "Wheels and tyres": "Колёса и шины",
    "Lights": "Фары",
    "Menu name and logo": "Название и логотип в меню",
    "Menu stats": "Характеристики в меню",
    "RESULT": "РЕЗУЛЬТАТ",
    "Convert": "Перенести",
    "Discard": "Отменить",
    "Select folder…": "Выбрать папку…",
    "The Need for Speed Underground folder (the one with speed.exe)": "Папка Need for Speed Underground (та, где speed.exe)",
    "Select your Need for Speed Underground folder (the one with speed.exe)":
        "Выберите папку Need for Speed Underground (ту, где speed.exe)",
    "No Need for Speed Underground in %s": "В %s нет Need for Speed Underground",
    "That folder holds %s: only Underground can be read for now": "В этой папке %s: пока читается только Underground",
    "%s in %s: reading its cars…": "%s в %s: чтение машин…",
    "%s in %s · %d cars%s · experimental": "%s в %s · машин: %d%s · экспериментально",
    " (%d traffic cars and part folders left out)": " (без машин трафика и папок деталей: %d)",
    "%s · as its game shows it, in paint %d": "%s · как в своей игре, окраска %d",
    "HP2 · the car it replaces, as the game has it": "HP2 · заменяемая машина, как в игре",
    "Result, not saved yet · %s": "Результат, ещё не сохранён · %s",
    "in the menus: ": "в меню: ",
    "HP2 car": "машина HP2",
    "%s original": "%s в оригинале",
    "Result": "Результат",
    "Converting…": "Перенос…",
    "Convert again": "Перенести заново",
    "Converting: about 15 seconds.": "Перенос: около 15 секунд.",
    "Saving writes %s.": "Сохранение запишет: %s.",
    "Horn, wipers and scuffs stay %s's.": "Гудок, дворники и потёртости остаются от %s.",
    "Engine sound, wipers and scuffs stay %s's.": "Звук двигателя, дворники и потёртости остаются от %s.",
    "The safest slot: nothing unlocks it and the game never names it.":
        "Самый безопасный слот: его ничто не открывает и игра его нигде не называет.",
    "The HP version uses the same model and changes too.": "HP-версия использует ту же модель и тоже изменится.",
    "%s's own slot: where the game uses it, this car shows instead.":
        "Собственный слот %s: там, где игра его использует, будет эта машина.",
    "Original size (wheels move)": "Свой размер (колёса сдвигаются)",
    "Fit to %s's wheels": "Подогнать под колёса %s",
    "Physics (original size only)": "Физика (только при своём размере)",
    "model": "модель",
    "skins": "раскраски",
    "lights": "фары",
    "wheels": "колёса",
    "physics": "физика",
    "name picture": "картинка названия",
    "names": "названия",
    "specs": "характеристики",
    " and ": " и ",
    " in the texts": " в текстах",
    "engine sound": "звук двигателя",
    "collision": "столкновения",
    "%s's %s and %s": "%s: %s и %s",
    "Put %s back as the game has it?\n\nIts model and collision, its skins and lights in CARS/TEXTURES.tex, its "
    "wheels and physics in GLOBALB.BUN, and its name pictures, names and specs in the menus go back to the original. "
    "Other cars are not touched.":
        "Вернуть %s как в игре?\n\nЕё модель и столкновения, раскраски и фары в CARS/TEXTURES.tex, колёса и физика в "
        "GLOBALB.BUN, картинки названия, названия и характеристики в меню вернутся к оригиналу. Другие машины "
        "не затрагиваются.",
    "not saved": "не сохранено",

    # ---- Car stats, Disc image -----------------------------------------------------------------------------------------
    "The texts are saved in all six languages. All other physics values are on the Physics page.":
        "Тексты сохраняются на всех шести языках. Остальные значения физики — на странице «Физика машин».",
    "Car type": "Тип машины",
    "Mass (tonnes)": "Масса (тонн)",
    "Power × (torque curve)": "Мощность × (кривая момента)",
    "Grip × (tyres)": "Сцепление × (шины)",
    "Top speed limiter (mph)": "Ограничитель скорости (миль/ч)",
    "Brakes": "Тормоза",
    "Steering": "Руление",
    "Gears (1–6)": "Передачи (1–6)",
    "Final drive": "Главная передача",
    "Drag": "Сопротивление",
    "Builds a PS2 disc image with all your changes, for PCSX2, OPL or a burned disc. The boot files, the PS2 logo and "
    "the system modules come from the original image; the game's archive is rebuilt from the installed game.":
        "Собирает образ диска PS2 со всеми вашими изменениями для PCSX2, OPL или записи на диск. Загрузочные файлы, "
        "логотип PS2 и системные модули берутся из оригинального образа; архив игры собирается заново из "
        "установленной игры.",
    "Original image (.iso)": "Оригинальный образ (.iso)",
    "New image": "Новый образ",
    "Browse…": "Обзор…",
    "Build disc image": "Собрать образ диска",
    "The original must be the disc the game was installed from; it is only read. Only the game's own files go in: "
    "the port's translations, menu pages and settings stay in the port. Resized textures are not recommended on a "
    "disc yet (they are listed before the image is built); models much denser than the originals may lose parts of a "
    "frame on a PS2. The image is read back and checked after it is built. Try it in PCSX2 before you burn a disc.":
        "Оригинал — тот диск, с которого ставилась игра; он только читается. В образ идут только файлы самой игры: "
        "переводы, страницы меню и настройки порта остаются в порте. Текстуры с изменённым размером на диске пока "
        "не рекомендуются (их список покажут до сборки); модели намного плотнее оригинальных могут терять куски "
        "кадра на PS2. После сборки образ читается и проверяется. Попробуйте его в PCSX2, прежде чем записывать диск.",
    "The original disc image": "Оригинальный образ диска",
    "The new disc image": "Новый образ диска",
    "%s already exists. Replace it?": "%s уже существует. Заменить?",
    "This car type has no texts of its own: it shows the first row's (the Corvette's).\n":
        "У этого типа машины нет своих текстов: показываются тексты первой строки (Corvette).\n",
    "The same texts show for: %s": "Те же тексты показываются для: %s",
    "0-60 mph (s)": "0-60 миль/ч (с)",
    "Top speed (mph)": "Макс. скорость (миль/ч)",
    "Top speed (km/h)": "Макс. скорость (км/ч)",
    "Power (BHP)": "Мощность (л.с.)",
    "Full name": "Полное название",
    "Short name": "Короткое название",

    # ---- All files -----------------------------------------------------------------------------------------------------
    "car geometry": "геометрия машины",
    "texture pack": "набор текстур",
    "bundle": "пакет",
    "texts": "тексты",
    "movie": "ролик",
    "sound bank index": "индекс звукового банка",
    "sound bank": "звуковой банк",
    "music": "музыка",
    "speech": "речь",
    "sound (unused build file)": "звук (неиспользуемый файл сборки)",
    "demo replay": "повтор демо",
    "markers": "метки",
    "cut-scene camera": "камера заставки",
    "cut-scene": "заставка",
    "engine sound curves": "кривые звука двигателя",
    "speech events": "события речи",
    "PS2 module": "модуль PS2",
    "the game's program": "программа игры",
    "disc tag": "метка диска",
    "PS2 icon": "значок PS2",
    "speech table": "таблица речи",
    "the port: the game's file index": "порт: индекс файлов игры",
    "the port: its translations and text overrides": "порт: его переводы и замены текстов",
    "the port: its cursor": "порт: его курсор",
    "written by the installer for reading; the game does not read it": "записан установщиком для чтения; игра его не читает",
    "the program opens only JukeboxM.JBC (and the demo disc's)": "программа открывает только JukeboxM.JBC (и с демодиска)",
    "a build file, no reference in the program": "файл сборки, в программе на него ссылок нет",
    "a note of the disc": "заметка на диске",
    "the program asks for PAL.TAG, not this": "программа запрашивает PAL.TAG, а не этот",
    "backup: the original, kept by the mod tool": "копия: оригинал, сохранённый модтулом",
    "not in the game's index: the game can't see it": "нет в индексе игры: игра его не видит",
    "empty in the original": "пустой в оригинале",
    "used: the game asks for it by name": "используется: игра запрашивает его по имени",
    "used: read in the port's test runs": "используется: читался в тестовых прогонах порта",
    "used: its numbered family is read": "используется: читается его нумерованное семейство",
    "unused: ": "не используется: ",
    "not seen in the port's test runs (may still be used: cut-scenes, regions, demos)":
        "не встречался в тестовых прогонах порта (может использоваться: заставки, регионы, демо)",
    "Scan files": "Проверить файлы",
    "Show": "Показать",
    "all": "все",
    "used": "используемые",
    "unused or not seen": "неиспользуемые или не встречавшиеся",
    "port files and backups": "файлы порта и копии",
    "empty": "пустые",
    "TYPE": "ТИП",
    "PAGE": "СТРАНИЦА",
    "STATUS": "СОСТОЯНИЕ",
    "Used: the game asks for the file by name, or the port read it in its test runs (the five recorded demos), or a "
    "file of the same numbered family was read. Unused: no name the game builds matches it. Files outside the index "
    "belong to the port.":
        "Используется: игра запрашивает файл по имени, или порт читал его в тестовых прогонах (пять записанных "
        "демо), или читался файл того же нумерованного семейства. Не используется: ни одно имя, которое строит "
        "игра, ему не соответствует. Файлы вне индекса принадлежат порту.",
    "Press Scan files to check every file (about a second).": "Нажмите «Проверить файлы», чтобы проверить все файлы (около секунды).",
    "%d files: %d used, %d unused or not seen": "файлов: %d; используются: %d; не используются или не встречались: %d",
    "scan files": "проверка файлов",

    # ---- Garage --------------------------------------------------------------------------------------------------------
    "0–60 mph": "0–60 миль/ч",
    "Top speed": "Макс. скорость",
    "Power": "Мощность",
    " s": " с",
    "s": "с",
    "mph": "миль/ч",
    "bhp": "л.с.",
    " mph": " миль/ч",
    " bhp": " л.с.",
    "Model": "Модель",
    "ENGINE TORQUE": "КРУТЯЩИЙ МОМЕНТ",
    "Press Enter or leave a field to keep a value; highlighted values are not saved yet.":
        "Нажмите Enter или уйдите из поля, чтобы принять значение; выделенные значения ещё не сохранены.",
    "Stats": "Характеристики",
    "What the car select screen shows, in all six languages.": "То, что показывает экран выбора машины, на всех шести языках.",
    "Play": "Играть",
    "Stop": "Стоп",
    "Open in Sound": "Открыть в «Звуках»",
    "SOUND": "ЗВУК",
    "SECONDS": "СЕКУНДЫ",
    "Normal": "Обычная",
    "HP version": "HP-версия",
    "no car type record": "нет записи типа машины",
    "%s · car type %s · class %s": "%s · тип %s · класс %s",
    "This car type has no texts of its own and shows the first row's (the Corvette's), so a change here appears on "
    "every car without its own row.\n":
        "У этого типа машины нет своих текстов, показываются тексты первой строки (Corvette), поэтому правка здесь "
        "появится у всех машин без своей строки.\n",
    "The same texts show for: %s.": "Те же тексты показываются для: %s.",
    "original %g": "оригинал %g",
    "idle %g · red line %g · max %g rpm": "холостые %g · красная зона %g · максимум %g об/мин",
    "Model: changed": "Модель: изменена",
    "Model: original": "Модель: оригинал",
    "Textures: changed": "Текстуры: изменены",
    "Textures: original": "Текстуры: оригинал",
    "HP physics": "Физика HP",
    "HP texts": "Тексты HP",
    "%s: %d unsaved": "%s: не сохранено %d",
    "%s: changed": "%s: изменено",
    "%s: original": "%s: оригинал",
    "Other cars have unsaved changes too (%s). Save them all?": "У других машин тоже есть несохранённые изменения (%s). Сохранить все?",
    "PNGs for %s (matched by texture name)": "PNG для %s (по именам текстур)",
    "No engine sound bank found for this car.": "Для этой машины не найден звуковой банк двигателя.",
    "%s. The Sounds page has unsaved changes in another bank; save or discard them there to hear this one.":
        "%s. На странице «Звуки» есть несохранённые изменения в другом банке; сохраните или отмените их там, чтобы "
        "послушать этот.",
    "Bank %s, engine of %s. Replace its sounds on the Sounds page.": "Банк %s, двигатель %s. Звуки заменяются на странице «Звуки».",

    # ---- Hood camera (viewer) ------------------------------------------------------------------------------------------
    "; own: %.2f m back, %+.2f m, %.1f deg down, %d deg across 16:9":
        "; свои: %.2f м назад, %+.2f м, %.1f° вниз, %d° по ширине 16:9",
    "no body": "нет кузова",
    "no windscreen": "нет лобового стекла",
    "no hood (foot %.2f m up, roof %.2f m)": "нет капота (низ на %.2f м, крыша %.2f м)",
    "foot %.2f m ahead, %.2f m up": "низ на %.2f м впереди, %.2f м вверх",

    # ---- Models --------------------------------------------------------------------------------------------------------
    "the menus: platform, car cover, the track select's tracks": "меню: подиум, чехол машины, трассы экрана выбора трассы",
    "the race: spikes, smoke bomb, rocket, barrel, bushes, ticket book, markers, drivers":
        "гонка: шипы, дымовая шашка, ракета, бочка, кусты, книжка штрафов, метки, водители",
    "the cut-scenes' drivers and cops": "водители и полицейские в заставках",
    "the %s's dashboard in the cockpit view": "приборная панель %s для вида из кабины",
    "View in 3D": "Смотреть в 3D",
    "View in 3D shows the selected models (all of them when none is selected). Export OBJ saves the file's models to "
    "one OBJ with its materials and textures. Import OBJ rebuilds the models it contains, in any shape; the others "
    "stay untouched. Their textures are on the Textures page.":
        "«Смотреть в 3D» показывает выбранные модели (все, если ничего не выбрано). «Экспорт OBJ» сохраняет модели "
        "файла в один OBJ с материалами и текстурами. «Импорт OBJ» пересобирает модели, которые в нём есть, любой "
        "формы; остальные не трогаются. Их текстуры — на странице «Текстуры».",
    "Double-click a model to view it. Changed files are marked ● in the list of files.":
        "Двойной щелчок по модели показывает её. Изменённые файлы отмечены ● в списке файлов.",
    "%s (models)": "%s (модели)",

    # ---- Search (Ctrl+K) -----------------------------------------------------------------------------------------------
    "%s — open in Garage": "%s — открыть в гараже",
    "View %s": "Смотреть %s",
    "four views": "четыре вида",
    "texture file": "файл текстур",
    "menu file": "файл меню",
    "command": "команда",
    "page": "страница",
    "car": "машина",
    "track": "трасса",
    "texture": "текстура",
    "sound": "звук",
    "Reload game": "Перечитать игру",
    "read the game folder again": "заново прочитать папку игры",
    "Change game folder…": "Сменить папку игры…",
    "Switch theme": "Сменить тему",
    "System, Light, Dark": "Системная, светлая, тёмная",
    "Collapse or expand menu": "Свернуть или развернуть меню",
    "Settings…": "Настройки…",
    "theme, accent colour, UI scale": "тема, цвет акцента, масштаб",
    "Install a mod package…": "Установить мод-пакет…",
    "Create a mod package from your changes": "Создать мод-пакет из своих изменений",
    "how to use the modding suite": "как пользоваться модтулом",
    "Show log": "Показать лог",
    "↑ ↓ select    Enter open    Esc close": "↑ ↓ выбор    Enter открыть    Esc закрыть",

    # ---- Menu screens --------------------------------------------------------------------------------------------------
    "dark box": "тёмная подложка",
    "fixed width": "моноширинный",

    # ---- Tracks --------------------------------------------------------------------------------------------------------
    "VIEW": "ПРОСМОТР",
    "Open track viewer": "Открыть просмотр трассы",
    "MODELS": "МОДЕЛИ",
    "Export OBJ (mesh only)…": "Экспорт OBJ (только сетка)…",
    "Import rebuilds the models the OBJ contains and updates their culling boxes. Collision, AI routes and cameras "
    "are not changed: cars still drive on the old ground, so move the road only a little.":
        "Импорт пересобирает модели из OBJ и обновляет их рамки отсечения. Столкновения, маршруты ИИ и камеры не "
        "меняются: машины по-прежнему едут по старой земле, поэтому сдвигайте дорогу совсем немного.",
    "Select a track": "Выберите трассу",
    "HOW A TRACK IS MADE": "КАК УСТРОЕНА ТРАССА",
    "A track is TRACKS\\TRACKB<nn>.BUN: ten lists of models (the same format as the cars) placed by scenery sections. "
    "Its textures are in TEX<nn>TRACK.tex and TEX<nn>LOCATION.tex: edit them on the Textures page.\n\nExport OBJ "
    "saves <TRACK>.obj, each model in its own space (the road and the ground in world space): this is the file to "
    "edit and import back. It also saves <TRACK>_world.obj, the whole track assembled, for reference. A model used in "
    "several places changes everywhere.\n\nOpen track viewer shows the track in four views with its collision, AI "
    "lanes, starting grids and replay cameras.":
        "Трасса — это TRACKS\\TRACKB<nn>.BUN: десять списков моделей (в том же формате, что и машины), расставленных "
        "по участкам декораций. Её текстуры — в TEX<nn>TRACK.tex и TEX<nn>LOCATION.tex: правьте их на странице "
        "«Текстуры».\n\n«Экспорт OBJ» сохраняет <TRACK>.obj, каждую модель в своей системе координат (дорогу и "
        "землю — в мировой): этот файл правят и импортируют обратно. Ещё он сохраняет <TRACK>_world.obj — всю "
        "трассу в сборе, для справки. Модель, стоящая в нескольких местах, меняется везде.\n\n«Открыть просмотр "
        "трассы» показывает трассу в четырёх видах со столкновениями, маршрутами ИИ, стартовыми решётками и "
        "камерами повтора.",
    "%s · %.1f MB · %s": "%s · %.1f МБ · %s",
    "changed": "изменён",
    "original": "оригинал",
    "Import": "Импорт",
    "Save the rebuilt %s to the game?\nThe original file is kept as .orig.":
        "Сохранить пересобранный %s в игру?\nОригинальный файл сохранится как .orig.",

    # ---- Car physics ---------------------------------------------------------------------------------------------------
    "Restore original…": "Вернуть оригинал…",
    "ALL CAR TYPES": "ВСЕ ТИПЫ МАШИН",
    "Export all as JSON…": "Экспорт всех в JSON…",
    "Import JSON…": "Импорт JSON…",
    "HP versions (…HP) have their own records. Changing the mass or the size recalculates the inertia. The menu specs "
    "(0-60, top speed, BHP) are texts: edit them on the Texts page.":
        "У HP-версий (…HP) свои записи. При смене массы или размера инерция пересчитывается. Характеристики в меню "
        "(0-60, макс. скорость, мощность) — это тексты: правьте их на странице «Тексты».",
    "Compare with": "Сравнить с",
    "Double-click a value to edit it.": "Двойной щелчок по значению — изменить его.",
    "FIELD": "ПОЛЕ",
    "value": "значение",
    "note": "примечание",
    "%s (original)": "%s (оригинал)",
    "Select a car type to see its torque curve": "Выберите тип машины, чтобы увидеть кривую момента",
    "torque from idle to max rpm · dashed line: red line": "момент от холостых до максимальных оборотов · пунктир: красная зона",
    "compared": "сравнение",
    "number": "число",
    "Restore the original GLOBALB.BUN?\n\nIt also holds menu textures and screens: their changes are undone too.":
        "Вернуть оригинальный GLOBALB.BUN?\n\nВ нём также текстуры и экраны меню: их изменения тоже отменятся.",
    "Wheels": "Колёса",
    "Body": "Кузов",
    "Tyres": "Шины",
    "Suspension": "Подвеска",
    "Gearbox": "Коробка передач",
    "Engine": "Двигатель",
    "Aero": "Аэродинамика",
    "Control": "Управление",
    "General": "Общее",
    "forward, m": "вперёд, м",
    "left, m": "влево, м",
    "up, m": "вверх, м",
    "the drawn wheel moved sideways, m": "сдвиг нарисованного колеса вбок, м",
    "m, the box the physics uses": "м, габариты для физики",
    "grip when sliding": "сцепление при скольжении",
    "m, the wheel drawn": "м, нарисованное колесо",
    "part of the red line": "доля от красной зоны",
    "rear's share: 1 rear drive, 0 front, between: four wheel": "доля задних: 1 задний привод, 0 передний, между: полный",
    "the limiter starts 100 below": "ограничитель начинается на 100 ниже",
    "torque curve, idle to max RPM evenly": "кривая момента, от холостых до максимальных оборотов равномерно",
    "hand brake": "ручной тормоз",
    "front's share": "доля передних",
    "top speed, mph": "макс. скорость, миль/ч",
    "1 on the HP versions": "1 у HP-версий",
    "class 0..9": "класс 0..9",

    # ---- Texts ---------------------------------------------------------------------------------------------------------
    "TABLE": "ТАБЛИЦА",
    "Export table…": "Экспорт таблицы…",
    "Import table…": "Импорт таблицы…",
    "The table is tab-separated UTF-8 for Excel, LibreOffice or any text editor. Only characters in the game's fonts "
    "can be shown.":
        "Таблица — UTF-8 с табуляциями, для Excel, LibreOffice или любого текстового редактора. Показаться могут "
        "только символы, которые есть в шрифтах игры.",
    "Include the port's texts (data/lang)": "Добавить тексты порта (data/lang)",
    "Double-click a line to edit it. @ is a line break, \\x80.. are pad buttons, %s and %d are filled in by the game.":
        "Двойной щелчок по строке — изменить её. @ — перенос строки, \\x80.. — кнопки геймпада, %s и %d подставляет игра.",
    " port": " порт",
    "Text %d": "Текст %d",
    "Text": "Текст",
    "Restore the original texts in all languages?": "Вернуть оригинальные тексты на всех языках?",

    # ---- Menu screens --------------------------------------------------------------------------------------------------
    "Game files": "Файлы игры",
    "Port layout (read-only)": "Раскладка порта (только чтение)",
    "Capture port menus…": "Снять меню порта…",
    "Open capture…": "Открыть снимок…",
    "SCREENS": "ЭКРАНЫ",
    "OBJECTS": "ОБЪЕКТЫ",
    "OBJECT": "ОБЪЕКТ",
    "Scale X": "Масштаб X",
    "Scale Y": "Масштаб Y",
    "Layer (0–28)": "Слой (0–28)",
    "Visible (0/1)": "Видимость (0/1)",
    "Colour (RGBA hex)": "Цвет (RGBA hex)",
    "Text ID (0 = literal text)": "ID текста (0 = текст как есть)",
    "Texture": "Текстура",
    "Apply": "Применить",
    "Save preview as PNG…": "Сохранить просмотр в PNG…",
    "Show hidden objects": "Показывать скрытые объекты",
    "Drag an object to move it. The preview shows what the data says; the game's code moves some objects (slides, the "
    "scrolling text, the car list) and fills in the texts it prints.":
        "Перетащите объект, чтобы сдвинуть его. Просмотр показывает то, что записано в данных; код игры двигает "
        "некоторые объекты (слайды, бегущую строку, список машин) и подставляет тексты, которые выводит.",
    " [port: %s]": " [порт: %s]",
    "text": "текст",
    "picture": "картинка",
    " (hidden)": " (скрыт)",
    "The port's menus": "Меню порта",
    "The game will start for a few seconds to load its menus, then close by itself. Continue?":
        "Игра запустится на несколько секунд, чтобы загрузить меню, и закроется сама. Продолжить?",
    "Restore the original %s?\n\nIt also holds textures%s: they are restored too.":
        "Вернуть оригинальный %s?\n\nВ нём также текстуры%s: они тоже вернутся.",
    " and the car physics": " и физика машин",

    # ---- Music, Sounds -------------------------------------------------------------------------------------------------
    "PLAY": "ВОСПРОИЗВЕДЕНИЕ",
    "Play original": "Играть оригинал",
    "TRACKS": "ТРЕКИ",
    "Add track…": "Добавить трек…",
    "Track info…": "Сведения о треке…",
    "Remove track": "Убрать трек",
    "Move up": "Выше",
    "Move down": "Ниже",
    "SOUND OF A TRACK": "ЗВУК ТРЕКА",
    "THIS SOURCE": "ЭТОТ ИСТОЧНИК",
    "Replace with file…": "Заменить файлом…",
    "Replace with WAV…": "Заменить WAV…",
    "Import WAV folder…": "Импорт папки WAV…",
    "ALL GAME SOUND": "ВЕСЬ ЗВУК ИГРЫ",
    "Export all game sound…": "Экспорт всего звука игры…",
    "Import game sound…": "Импорт звука игры…",
    "BAN & DAT Rewrite…": "Перезапись BAN и DAT…",
    "Source": "Источник",
    "rate (Hz)": "частота (Гц)",
    "TRACK": "ТРЕК",
    "seconds": "секунды",
    "channels": "каналы",
    "genre": "жанр",
    "plays": "играет",
    "kind": "вид",
    "size": "размер",
    "frames": "кадры",
    "stereo": "стерео",
    "mono": "моно",
    ", loops": ", петля",
    "bank %d  %s": "банк %d  %s",
    "%d clips": "клипов: %d",
    "clip %d": "клип %d",
    "  (engine of %s)": "  (двигатель %s)",
    "Artist": "Исполнитель",
    "Title": "Название",
    "Album": "Альбом",
    "Genre": "Жанр",
    "Plays": "Играет",
    "Plays by default: %s (each player can change it on the Jukebox screen).\nName in the file: %s (%d of %d letters)":
        "Играет по умолчанию: %s (каждый игрок может поменять это на экране музыкального автомата).\nИмя в файле: %s "
        "(%d из %d букв)",
    "Track %d": "Трек %d",
    "%d music files": "музыкальных файлов: %d",
    "New track: %s": "Новый трек: %s",
    " (%d of %d)": " (%d из %d)",
    "Remove %d track(s) from the music?\n\n%s\n\nNothing changes in the game until Save to game.":
        "Убрать треки из музыки (%d)?\n\n%s\n\nВ игре ничего не изменится до «Сохранить в игру».",
    "reading %s…": "чтение %s…",
    "couldn't read the original: %s": "не удалось прочитать оригинал: %s",
    "a track of its own: not in the original": "собственный трек: в оригинале его нет",
    "replaced: click a waveform to play it from there, or use Play / Play original":
        "заменён: щёлкните по волне, чтобы играть с этого места, или используйте «Играть» / «Играть оригинал»",
    "can't read it: %s": "не читается: %s",
    "Export sounds to": "Куда экспортировать звуки",
    "Folder of WAVs for %s": "Папка с WAV для %s",
    "Export all game sound to": "Куда экспортировать весь звук игры",
    "Folder with Effects, Music and Speech to import": "Папка с Effects, Music и Speech для импорта",
    "Import game sound": "Импорт звука игры",
    "Every WAV under %s is imported by its folder and name, in the layout Export all game sound uses: "
    "Effects\\<BANK>, Music, Speech\\<LANGUAGE>. Part of the tree is enough.\n\nWAVs identical to the current sound "
    "are skipped. Changed files keep the original (.orig).\n\nClose the game first. Continue?":
        "Каждый WAV в %s импортируется по своей папке и имени, в той раскладке, что даёт «Экспорт всего звука игры»: "
        "Effects\\<BANK>, Music, Speech\\<LANGUAGE>. Достаточно части дерева.\n\nWAV, совпадающие с текущим звуком, "
        "пропускаются. У изменённых файлов остаётся оригинал (.orig).\n\nСначала закройте игру. Продолжить?",
    "Speech WAVs: a folder of them%s, or a folder with Speech\\<LANGUAGE>":
        "WAV речи: папка с ними%s или папка с Speech\\<LANGUAGE>",
    " (for %s)": " (для %s)",
    "BAN & DAT Rewrite": "Перезапись BAN и DAT",
    "No speech WAVs in %s.\n\nThey need the names Export gives them (bank0003_19AddPrime_clip00.wav), either directly "
    "in the folder with a Speech source selected above, or in Speech\\<LANGUAGE> folders.":
        "В %s нет WAV речи.\n\nИм нужны имена, которые даёт экспорт (bank0003_19AddPrime_clip00.wav): либо прямо в "
        "папке при выбранном выше источнике Speech, либо в папках Speech\\<LANGUAGE>.",
    "%s\n\nFor each language the original speech is rebuilt with these WAVs, each clip at its own length, and saved "
    "to the game. Earlier imports are replaced: any clip not in the folder goes back to the original.\n\nClose the "
    "game first. Continue?":
        "%s\n\nДля каждого языка оригинальная речь пересобирается с этими WAV, каждый клип своей длины, и "
        "сохраняется в игру. Прежние импорты заменяются: клип, которого нет в папке, возвращается к "
        "оригиналу.\n\nСначала закройте игру. Продолжить?",
    "Music file": "Музыкальный файл",
    "Select a movie": "Выберите ролик",
    "MOVIE": "РОЛИК",
    "Replace with video…": "Заменить видео…",
    "Export as AVI…": "Экспорт в AVI…",
    "Export saves an MJPEG AVI with its sound, for any player or editor. Replace takes any video OpenCV reads (MP4, "
    "AVI, MKV…), scaled to the movie's size at 30 frames a second. Menu movies are 256x384 and stretched to fit the "
    "panel; intro movies are 512x256 with sound from a WAV (or silent).":
        "Экспорт сохраняет MJPEG AVI со звуком для любого плеера или редактора. Замена принимает любое видео, "
        "которое читает OpenCV (MP4, AVI, MKV…), с масштабом под размер ролика и 30 кадрами в секунду. Ролики "
        "меню — 256x384 и растягиваются под панель; вступительные ролики — 512x256 со звуком из WAV (или без "
        "звука).",
    "Export movies to": "Куда экспортировать ролики",
    "Video for %s": "Видео для %s",
    "Sound": "Звук",
    "This movie has sound. Choose a WAV for it?\n(No = silent)": "У этого ролика есть звук. Выбрать для него WAV?\n(Нет = без звука)",
    "Sound for %s": "Звук для %s",
    "Quality": "Качество",
    "Picture quality, 50 to 95 (higher means a larger file):": "Качество картинки, от 50 до 95 (больше — крупнее файл):",
    "end (%d frames)": "конец (%d кадров)",
    "frame %d of %d, %.1f s": "кадр %d из %d, %.1f с",
    "Select a sound to see its waveform": "Выберите звук, чтобы увидеть его волну",
    "can't play: %s": "не воспроизводится: %s",

    # ---- Texture zoom --------------------------------------------------------------------------------------------------
    "Current": "Текущая",
    "Original": "Оригинал",
    "Side by side": "Рядом",
    "Space: switch": "Пробел: переключить",
    "Show transparency (A)": "Показать прозрачность (A)",
    "Wheel: zoom   Drag: pan": "Колесо: масштаб   Перетаскивание: сдвиг",
    " · original %d x %d": " · оригинал %d x %d",

    # ---- the 3D viewers ------------------------------------------------------------------------------------------------
    "%s — viewer": "%s — просмотр",
    "Detail": "Детализация",
    "Skin": "Раскраска",
    "Wireframe": "Каркас",
    "Hood camera": "Камера на капоте",
    "3D view unavailable: PyOpenGL / pyopengltk not installed.": "3D-просмотр недоступен: не установлены PyOpenGL / pyopengltk.",
    "Behind the windscreen (m)": "За лобовым стеклом (м)",
    "Higher (m)": "Выше (м)",
    "Looking down (deg)": "Взгляд вниз (°)",
    "Lens across 16:9 (deg)": "Объектив по ширине 16:9 (°)",
    "The port's": "Как в порте",
    "Left drag: rotate   Right drag or wheel: zoom   Middle drag: pan":
        "Левая кнопка: вращать   Правая кнопка или колесо: масштаб   Средняя кнопка: сдвиг",
    "No hood view for this car (%s)": "Для этой машины нет вида с капота (%s)",
    "eye %.2f m %s the middle, %.2f m up; lens %d (%s)": "глаз на %.2f м %s середины, на %.2f м вверх; объектив %d (%s)",
    "ahead of": "впереди",
    "behind": "позади",
    "%s: %d triangles (body %d)": "%s: треугольников %d (кузов %d)",
    "Open in window": "Открыть в окне",
    "%d triangles": "%d треуг.",
    "3D view unavailable: no OpenGL.": "3D-просмотр недоступен: нет OpenGL.",
    "%s: %d triangles": "%s: треугольников %d",
    "Racing routes": "Гоночные маршруты",
    "Road edges": "Края дороги",
    "AI lines": "Линии ИИ",
    "Traffic lanes": "Полосы трафика",
    "Top": "Сверху",
    "Free": "Свободная",
    "Driver": "Водитель",
    "Scene": "Сцена",
    "Collision": "Столкновения",
    "Lanes": "Маршруты",
    "Marks": "Отметки",
    "Starting grids": "Стартовые решётки",
    "Start lines and split points": "Линии старта и отсечки",
    "Replay cameras": "Камеры повтора",
    "Camera trigger zones (map views)": "Зоны переключения камер (на карте)",
    "%s  —  %s triangles  ·  %s collision polygons  ·  %d routes, %d of them traffic":
        "%s  —  треугольников %s  ·  полигонов столкновения %s  ·  маршрутов %d, из них трафика %d",
    "1 view": "1 вид",
    "4 views": "4 вида",
    "Direction": "Направление",
    "Forward": "Прямое",
    "Backward": "Обратное",
    "Grid position": "Место на старте",
    "Go there": "Перейти",
    "Drive on collision": "Езда по столкновениям",
    "Lanes layer": "Слой маршрутов",
    "Marks layer": "Слой отметок",
    "Overview": "Обзор",
    "Measure": "Измерить",
    "LANES": "МАРШРУТЫ",
    "COLLISION": "СТОЛКНОВЕНИЯ",
    "Map: drag to pan   Wheel: zoom   W A S D: move   Right-click: place the driver":
        "Карта: перетаскивание — сдвиг   Колесо: масштаб   W A S D: движение   Правый щелчок: поставить водителя",
    "Left drag: rotate   Wheel or right drag: zoom   Middle drag: pan   W A S D Q E: fly (Shift: faster)":
        "Левая кнопка: вращать   Колесо или правая кнопка: масштаб   Средняя кнопка: сдвиг   W A S D Q E: полёт "
        "(Shift: быстрее)",
    "Driver: W accelerate   S brake/reverse   A D steer   Shift: more power   Left drag: look around":
        "Водитель: W газ   S тормоз/назад   A D руль   Shift: больше мощности   Левая кнопка: осмотреться",
    "Driver: W A S D move   Q E down/up   Shift: faster   Left drag: look around":
        "Водитель: W A S D движение   Q E вниз/вверх   Shift: быстрее   Левая кнопка: осмотреться",
    "Measuring: click to add a point   Backspace: remove the last point   Esc: clear":
        "Измерение: щелчок добавляет точку   Backspace: убрать последнюю   Esc: очистить",
    "   ·   Click: inspect": "   ·   Щелчок: осмотреть",
    "   ·   Double-click: one view / four views": "   ·   Двойной щелчок: один вид / четыре вида",
    "no collision surface there": "там нет поверхности столкновения",
    "x %.1f  y %.1f: no collision polygon there": "x %.1f  y %.1f: там нет полигона столкновения",
    "wall": "стена",
    "underside": "низ",
    "infinitely high": "бесконечно высокий",
    "tall (heights x4)": "высокий (высоты x4)",
    "polygon %d · %s (terrain %d) · flags 0x%02x%s · %d corners · slope %.0f° · x %.1f  y %.1f  z %.2f":
        "полигон %d · %s (покрытие %d) · флаги 0x%02x%s · углов %d · уклон %.0f° · x %.1f  y %.1f  z %.2f",
    "ruler: x %.1f  y %.1f  z %.2f — click the next point": "линейка: x %.1f  y %.1f  z %.2f — щёлкните следующую точку",
    "ruler: %d points · last %.1f m · total %.1f m (%.1f m on the map) · height %+.1f m":
        "линейка: точек %d · последний %.1f м · всего %.1f м (%.1f м на карте) · высота %+.1f м",
    "Collision and lanes of %s": "Столкновения и маршруты %s",
    "can't save %s: %s": "не удалось сохранить %s: %s",
    "saved %s (and %s.mtl), in the same space as the track's _world.obj":
        "сохранено %s (и %s.mtl), в той же системе координат, что и _world.obj трассы",
    "this track has no %s starting grid": "у этой трассы нет стартовой решётки (%s)",
    "no road under the driver: collision driving is off": "под водителем нет дороги: езда по столкновениям выключена",
    "the end of the road surface": "конец дорожного покрытия",
    "%d km/h   x %.0f  y %.0f  z %.1f   %s": "%d км/ч   x %.0f  y %.0f  z %.1f   %s",
    # the collision's terrains (hp2track.TERRAINS)
    "none": "нет",
    "road": "дорога",
    "dirt": "грунт",
    "dirt road": "грунтовая дорога",
    "puddle": "лужа",
    "deep water": "глубокая вода",
    "grass": "трава",
    "sand": "песок",
    "snow": "снег",
    "dirt shoulder": "грунтовая обочина",
    "sand shoulder": "песчаная обочина",
    "snow shoulder": "снежная обочина",
    "sidewalk": "тротуар",
    "snow sidewalk": "заснеженный тротуар",
    "rock": "скала",
    "wood wall": "деревянная стена",
    "cactus wall": "стена из кактусов",
    "solid wall": "сплошная стена",
    "boardwalk": "дощатый настил",
    "cobblestone": "брусчатка",
    "mud puddle": "грязная лужа",
    "rough road": "неровная дорога",
    "grass shoulder": "травяная обочина",
    "autumn leaves": "осенние листья",
    "autumn leaves shoulder": "обочина с листьями",
    "mulch": "мульча",
    "mulch shoulder": "обочина с мульчей",
    "road (autumn)": "дорога (осень)",
    "plant": "растение",
    "post": "столб",
    "metal grate": "металлическая решётка",
    "pothole": "выбоина",

    # ---- Help, About ---------------------------------------------------------------------------------------------------
    "Help - %s": "Справка — %s",
    "How to use the modding suite": "Как пользоваться модтулом",
    "OK": "ОК",
    " About": " О программе",
    " Help": " Справка",
    "About - %s": "О программе — %s",
    "Version %s\nMade by %s, %s": "Версия %s\nАвтор: %s, %s",

    # ---- jobs in the status line (the log keeps them in English) -------------------------------------------------------
    "save sound": "сохранение звука",
    "export sounds": "экспорт звуков",
    "export all sound": "экспорт всего звука",
    "import game sound": "импорт звука игры",
    "capture port menus": "снимок меню порта",
    "build disc image": "сборка образа диска",
    "restore all originals": "возврат всех оригиналов",
}


HELP = """\
NFSHP2 Modding suite открывает машины, трассы, модели, текстуры, тексты, меню, звук и ролики установленного порта \
на ПК, показывает их и сохраняет ваши изменения обратно в игру. Он работает с распакованными файлами в папке \
data\\ порта, а не с образом диска.

Когда файл меняется впервые, оригинал сохраняется рядом как <файл>.orig, и «Вернуть оригинал» возвращает его. \
Каждое следующее сохранение тоже хранит версию, которую заменяет (последние 5 на файл, в modsuite\\history рядом \
с data\\), так что любое сохранение можно отменить на странице «Изменения». Изменённый файл записывается целиком и \
только потом подменяет старый, поэтому неудачное сохранение никогда не оставит файл записанным наполовину.

ПАПКА ИГРЫ
Папка игры находится сама там, куда её поставил установщик порта. Если нет, нажмите «Папка…» внизу бокового меню \
и выберите папку, в которой лежит speed.exe. «Обновить» заново читает игру.

ОКНО
В боковом меню слева — разделы: «Машины», «Трассы», «Модели», «Тексты и меню», «Звук и видео», «Инструменты» и \
«Правки и моды». Вкладки под заголовком — страницы раздела; раздел открывается на той странице, где вы были в \
последний раз. Ctrl+PgUp и Ctrl+PgDn проходят по всем страницам. Кнопка вверху бокового меню (или Ctrl+B) сворачивает \
его в полоску значков и разворачивает обратно. Число на значке «Правки и моды» — количество несохранённых \
изменений. Заголовок показывает, где вы; на страницах со списком «Фильтр» (Ctrl+F) сужает его. Строка внизу \
показывает последнее сообщение: зелёный — готово, жёлтый — идёт работа, красный — ошибка. «Лог» открывает полный лог.
    Поиск (Ctrl+K): введите часть имени, чтобы перейти к странице, машине, трассе, текстуре или файлу текстур, \
источнику звука, модели, файлу меню или ролику либо выполнить команду. Стрелки выбирают, Enter открывает, Esc \
закрывает.
    Файлы можно перетащить на окно, чтобы импортировать их: мод-пакет (.hp2mod) устанавливается; OBJ идёт к \
показанной машине («Все машины», «Гараж») или к выбранной трассе или модели («Трассы», «Модели»); PNG (или папка с \
ними) идут в показанный файл текстур или в текстуры машины в гараже; WAV (или папка) — в показанный источник звука; \
видео заменяет выбранный ролик; JSON идёт в «Физику машин», TSV — в «Тексты». Вопросы будут те же, что и у кнопок \
страницы.
    Настройки (шестерёнка внизу бокового меню): тема, цвет акцента и масштаб (от 100 до 175%, после перезапуска; \
«Перезапустить» делает это сразу), язык (English или русский, после перезапуска), графика предпросмотра \
(«Простая»: простое освещение; «Как в игре»: как их рисует игра — её освещение, материалы, краски машин и \
отражения экрана выбора машины) и «Пределы PS2».

ЛЮБАЯ СТРАНИЦА
Списки отмечают знаком ● то, что отличается от оригинала. В колонке справа — действия страницы: кнопка цвета \
акцента вносит вашу работу в игру («Импорт», «Заменить» или «Сохранить в игру» на страницах, где правки сначала \
копятся), «Отменить изменения» сбрасывает несохранённые правки, а «Вернуть оригинал» внизу возвращает оригинальные \
файлы.

МАШИНЫ
«Все машины»: машины, их части и уровни детализации, с машиной в 3D.
    Просмотр: левая кнопка вращает машину, правая кнопка или колесо меняют масштаб, средняя сдвигает. Детализация \
от A до D, «Каркас» и «Открыть в окне» для большого вида. Щелчок по раскраске справа показывает её на машине.
    «Экспорт OBJ» сохраняет каждую часть (этот файл правят и импортируют обратно), собранную машину и её текстуры: \
только сетку, раскраску по умолчанию, несколько раскрасок или все.
    «Импорт OBJ» принимает любую форму. Окно просмотра показывает машину до и после, а «Сохранить в игру» \
применяет её.
В Blender: импорт и экспорт с Up Z, Forward Y; имена объектов и материалов сохраняйте.

ГАРАЖ
Одна машина со всем, что игра для неё хранит. Полоса сверху выбирает машину (ту же, что и во «Всех машинах»); \
просмотр показывает её с названием и цифрами из меню; вкладки справа — её модель, текстуры, физика (и физика её \
HP-версии), тексты экрана выбора машины и звуковой банк двигателя.
    «Физика» и «Характеристики»: измените значение и нажмите Enter (или уйдите из поля). Выделенные значения ещё \
не сохранены; «Сохранить в игру» сохраняет физику и тексты вместе, «Отменить изменения» сбрасывает несохранённые \
правки этой машины.
    «Модель» и «Текстуры» импортируются так же, как во «Всех машинах» и «Текстурах»: OBJ или PNG с именами \
текстур.

ТЕКСТУРЫ
Все текстуры файла, экспорт в PNG и импорт обратно по имени. «Список» или «Плитки» показывают их строками или \
картинками.
    Увеличение (щелчок по просмотру или двойной щелчок в списке) открывает текстуру крупно. Колесо меняет масштаб \
(целые шаги сохраняют пиксели чёткими), перетаскивание сдвигает, A включает прозрачность. Если файл менялся, \
«Текущая», «Оригинал» и «Рядом» сравнивают её с оригиналом (Пробел переключает) в одном размере.
    PNG размера текстуры сохраняет её формат.
    PNG другого размера меняет размер текстуры, а 16-цветная текстура может стать 256-цветной. Файл вырастет на \
новые пиксели. В игре остаются пределы памяти PS2, поэтому делайте текстуры машин не больше, чем нужно.
    Одна текстура может занять столько текстурной памяти, сколько самая большая текстура игры (2048 блоков): до \
1024 x 1024 в 16 цветах или 1024 x 512 в 256. Большие не принимаются, а 256 цветов, которые не помещаются, \
остаются 16.
    Текстуры, которые берут пиксели другой текстуры (HP-версия, приборная панель в других цветах), сохраняют свои \
цвета.

ФИЗИКА МАШИН
Все значения каждого типа машины: колёса, шины, масса, подвеска, коробка передач, двигатель, аэродинамика, \
тормоза, максимальная скорость. Двойной щелчок по значению — изменить его. «Экспорт всех в JSON» и «Импорт JSON» \
работают сразу со многими машинами. «Сравнить с» показывает рядом значения другого типа машины с выделенными \
различиями. График под таблицей — крутящий момент от холостых до максимальных оборотов у обеих машин на одних \
осях (оригинал пунктиром, если менялся), красные зоны — штрихом.

ТРАССЫ
«Открыть просмотр трассы» показывает всю трассу так, как её рисует игра, сразу в четырёх видах («1 вид» \
увеличивает тот, по которому щёлкнули последним; двойной щелчок по виду делает то же и обратно). Заголовок \
каждого вида говорит, что это и что он показывает:
    Сверху: карта сверху. Перетаскивание сдвигает, колесо меняет масштаб; правый щелчок ставит водителя. Водитель — \
жёлтая стрелка с полем зрения; свободные виды — белые квадраты.
    Свободная: полёт над трассой. Левая кнопка вращает, колесо или правая кнопка меняют масштаб, средняя сдвигает, \
W A S D Q E — полёт (Shift: быстрее).
    Водитель: вид с места водителя. С «Ездой по столкновениям» вы едете по собственной поверхности столкновений \
трассы: W — газ, S — тормоз и задний ход, A D — руль, Shift даёт больше мощности; стены и ограждения \
останавливают, а нижняя строка показывает землю под вами. Без неё W A S D Q E двигают свободно. Левая кнопка — \
осмотреться.
    Сцена, Столкновения, Маршруты, Отметки: что показывает вид, в любом сочетании. Столкновения — поверхность, по \
которой ездят машины, раскрашенная по покрытию (дорога, обочина, трава, стены…: легенда внизу), полупрозрачно \
поверх сцены. Маршруты — пути ИИ: гоночные маршруты со стрелками по направлению, края дороги, которых держится \
ИИ, его линии движения и полосы трафика. Отметки — стартовые решётки (направление гонки жёлтым), линии старта \
(белые) и отсечки (синие) поперёк дороги и камеры повтора (фиолетовые): путь камеры, куда смотрит неподвижная, \
а на карте — участок дороги, где включается каждая камера. «Показать» на панели выбирает маршруты и отметки, а \
также каркас.
    Щелчок по виду (без перетаскивания) осматривает это место: полигон столкновения, его покрытие, флаги (стена, \
низ, высокий), уклон и высоту, и подсвечивает его. «Измерить»: каждый щелчок добавляет точку линейки, видной во \
всех видах; нижняя строка показывает последний отрезок, общую длину, длину на карте и перепад высоты. Backspace \
убирает последнюю точку, Esc очищает.
    «Экспорт OBJ» (в окне просмотра) сохраняет столкновения (по объекту на покрытие, стены отдельно), маршруты и \
пути камер линиями, в той же системе координат, что и _world.obj трассы, для Blender и похожих программ.
    Направление: прямое или обратное. Игра прячет часть объектов (ограждения, знаки, куски дороги) в каждом \
направлении, и просмотр тоже. «Место на старте» и «Перейти» ставят водителя на стартовую решётку этого \
направления (места с 1 по 8). «Обзор» снова показывает всю трассу. Окно запоминает свои виды и слои.
На странице: «Экспорт OBJ» сохраняет модели трассы, «Импорт OBJ» возвращает их. Столкновения и маршруты ИИ не \
меняются: машины по-прежнему едут по старой земле.

МОДЕЛИ
Модели, которые не входят в машину или трассу: приборные панели Barchetta, F50 и Spider для вида из кабины; \
подиум меню, чехол машины и маленькие трассы экрана выбора трассы; шипы, дымовая шашка, ракета, бочка, качающиеся \
кусты, книжка штрафов, метки, водители и полицейские в гонке; люди в заставках. Их можно смотреть в 3D, \
экспортировать в OBJ с текстурами и импортировать OBJ обратно (любой формы; модель показывается до и после \
сохранения).

ТЕКСТЫ
Тексты игры на шести её языках; двойной щелчок по строке — изменить её. «Добавить тексты порта» показывает \
собственные переводы и замены порта (data\\lang). «Экспорт таблицы» и «Импорт таблицы» используют UTF-8 с \
табуляциями.

ЭКРАНЫ МЕНЮ
Все экраны меню, нарисованные так, как их рисует игра. Перетащите объект, чтобы сдвинуть его, или измените его \
числа, цвет, текст или текстуру и нажмите «Применить». «Раскладка порта» показывает меню с собственными страницами \
и строками порта («Снять меню порта» запускает игру на несколько секунд, чтобы прочитать их).

МУЗЫКА
Треки музыкального автомата (SOUND\\JUKEBOXM.JBC). «Добавить трек…» добавляет музыкальные файлы (WAV, MP3, OGG, \
FLAC, AIFF; несколько сразу или перетаскиванием на окно) новыми треками в конец и сам переводит их в звук игры: \
файл, чьи теги дают название и жанр, добавляется без вопросов (исполнитель, название, альбом и жанр берутся из \
них, кириллица пишется латиницей, «-» становится пробелом, слишком длинное имя обрезается, повторное \
нумеруется); для файла без тегов поля трека спрашиваются.
    «Сведения о треке…» (или двойной щелчок) меняют исполнителя, название, альбом, жанр трека и где он играет по \
умолчанию: Off, World Racing (гонки без полиции), Hot Pursuit (гонки с полицией), Menu, Menu/Racing или Always; \
каждый игрок может поменять это на экране музыкального автомата. «Убрать трек» и «Выше» / «Ниже» меняют список. \
Жанры берутся из названий жанров треков. В самой игре есть место для 6 жанров, 20 треков на жанр и 32 треков \
всего; в порте для ПК после 0.17 таких пределов нет, и выбор каждого профиля хранится по имени трека. Новый \
профиль начинает с 6-го трека в меню, 8-го в гонках и 15-го в погонях, поэтому перестановка треков их меняет.
    «Заменить файлом…» ставит музыкальный файл вместо звука выбранного трека; «Играть», волны, экспорт и \
«Импорт папки WAV» работают как на странице «Звуки».

ЗВУКИ
Эффекты и речь: слушайте их, экспортируйте в WAV, заменяйте своими WAV. Волна выбранного звука видна под списком; \
когда он заменён (сохранён или нет), под ней видна волна оригинала, «Играть оригинал» играет его, а щелчок по \
любой волне играет с этого места.
    Много сразу: экспортируйте всё, отредактируйте нужные WAV, затем «Импорт папки WAV» вернёт каждый по имени \
(«Сохранить в игру» потом их сохранит).
    Весь звук игры: «Экспорт всего звука игры» сохраняет Effects\\<BANK>, Music и Speech\\<LANGUAGE>; «Импорт \
звука игры» импортирует такую папку или любую её часть (звуковой мод) за один раз, вместе с музыкой.
    WAV, оставленный точно таким, каким его экспортировали, пропускается, потому что каждое перекодирование \
немного теряет. У звукового чипа 2 МБ на все банки, загруженные одновременно, и в гонке из них свободно около \
270 КБ: импорт говорит, насколько вырос банк.

РОЛИКИ
Смотрите ролик, экспортируйте его в AVI со звуком или заменяйте любым видео (MP4, AVI, MKV…).

ИНСТРУМЕНТЫ
    Машина из Underground (экспериментально): ставит машину из NFS Underground вместо машины HP2, с её колёсами, \
тормозами, фарами, значками и первыми девятью окрасками как раскрасками. Её раскраска делается так, как это \
делает Underground (краска с линиями панелей, решётками и отделкой), и каждая часть берёт цвет своего материала \
в Underground (чёрный пластик, хром, рамки вокруг окон). Её физика (только при своём размере): шины, вес, \
подвеска, коробка передач, привод и двигатель, тяга двигателя пересчитывается на тонну заменяемой машины; руль, \
тормоза, прижимная сила и максимальная скорость остаются от заменяемой машины. Один раз выберите папку \
Underground; её машины — на полосе (машины трафика и папки деталей не показываются). Щёлкните по машине, чтобы \
посмотреть её, выберите машину HP2, которую она заменит (в игре 64 слота машин и все заняты: BMWM5 — самый \
безопасный), затем «Перенести» (около 15 секунд). Просмотр переключается между машиной из Underground, машиной HP2 \
как в игре и результатом; «Сохранить в игру» записывает результат, «Отменить» сбрасывает его. Меняется только эта \
машина: её модель, раскраски и фары в CARS/TEXTURES.tex и её колёса (и физика) в GLOBALB.BUN; правки других \
машин остаются. «Вернуть оригинал» так же возвращает эту машину HP2.
    Характеристики: то, что показывает экран выбора машины (название, 0-60, макс. скорость, мощность), и главные \
значения физики.
    Образ диска: образ диска PS2 со всеми вашими изменениями для PCSX2, OPL или записи на диск. Выберите \
оригинальный образ, с которого ставилась игра (он только читается); архив игры собирается заново из \
установленной игры, а всё остальное (загрузочные файлы, логотип PS2, системные модули) берётся из оригинала. \
Собственные переводы, страницы и настройки порта не включаются. После сборки образ читается и проверяется.
    Все файлы: каждый файл установки, что это и использует ли его игра («Проверить файлы»).

ИЗМЕНЕНИЯ
Каждый файл, который изменила программа: что это, когда, его размер сейчас и у оригинала, и мод, из которого он \
пришёл. Раскройте строку, чтобы увидеть прежние версии: «Вернуть эту версию» или «Вернуть оригинал» (текущий файл \
сначала сохраняется, так что и это можно отменить). «Несохранённые изменения» перечисляют правки, ждущие на других \
страницах: «Открыть страницу», «Сохранить» или «Сохранить всё». «Очистить историю» освобождает место, которое \
занимают старые версии.

МОД-ПАКЕТЫ
Мод одним файлом (.hp2mod), чтобы делиться: название, автор, версия, описание и включённые изменённые файлы. \
«Установить пакет» (или перетаскивание на окно) кладёт его файлы в игру и сначала говорит, какие файлы он меняет \
и не изменён ли уже какой-то из них (вами или другим модом). «Удалить пакет» возвращает то, что он заменил.

ПРЕДЕЛЫ
Текстуры до 1024 x 1024 в 16 цветах или 1024 x 512 в 256. В гонке на все машины вместе свободно около 5 МБ \
памяти игры. Столкновения и физика не следуют за новой формой: меняйте их в «Физике машин».
Настройки > «Пределы PS2»: «Вкл» (по умолчанию) после каждой работы предупреждает, если файлы игры не помещаются \
в PS2: картинки больше 1024 по стороне, звуковая память, 6 жанров / 20 на жанр / 32 трека музыкального автомата, \
память машин в гонке; «Проверить» смотрит всё. «Выкл» — для порта на ПК, который рисует картинки до 2048 по \
стороне и снимает ограничения музыкального автомата: таких предупреждений нет. В порте остаются звуковая память и \
текстурная память игры, поэтому то, что их превышает, не принимается в любом случае. Когда предел включён, полоса \
над строкой статуса показывает, насколько заполнены отсеки памяти PS2 для открытой страницы (звуковая память, \
память машин, самая большая картинка, музыкальный автомат), с жёлтой линией на запасе и красной на пределе; она \
пересчитывается сама, когда меняется файл игры. Мышь над строкой показывает, что её заполняет.

ИЗ КОМАНДНОЙ СТРОКИ
    ModManager.exe [папка игры]           окно
    ModManager.exe --selftest GAME OUT     проверяет все части, ничего не пишет в игру
    python hp2assets.py --help             та же работа без окна (в папке программы)
"""
