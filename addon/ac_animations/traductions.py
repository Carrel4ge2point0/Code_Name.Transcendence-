"""Textes de l'add-on en français (clé), anglais, chinois simplifié et russe.

La langue suit le réglage « Langue » de l'add-on ; en « Auto », celle de l'interface de Blender
(français si Blender est en français, chinois, russe, sinon anglais).
"""
import re

import bpy

LANGUES = [
    ("AUTO", "Auto", ""),
    ("fr", "Français", ""),
    ("en", "English", ""),
    ("zh", "中文", ""),
    ("ru", "Русский", ""),
]

# français : (anglais, chinois, russe)
T = {
    # liste depuis le traceur
    "Liste depuis le traceur…": ("List from the tracer…", "从追踪器生成列表…", "Список из трассировщика…"),
    "Pas de traceur pour ce jeu": ("No tracer for this game", "这个游戏没有追踪器", "Для этой игры нет трассировщика"),
    "Indique le dossier des relevés du PC dans les préférences de l'add-on": ("Set the PC tracer folder in the add-on preferences", "请在插件设置中填写电脑上的追踪记录文件夹", "Укажите папку записей ПК в настройках дополнения"),
    "Aucun relevé trouvé : {}": ("No tracer record found: {}", "未找到追踪记录：{}", "Запись трассировщика не найдена: {}"),
    "Aucune animation": ("No animation", "没有动画", "Нет анимаций"),
    "Aucune animation nommée dans le relevé": ("No named animation in the record", "记录中没有已命名的动画", "В записи нет анимаций с именем"),
    "{} animations du héros dans le relevé": ("{} hero animations in the record", "记录中有 {} 个主角动画", "{} анимаций героя в записи"),
    "Chaîne {}": ("Chain {}", "动画链 {}", "Цепочка {}"),
    "Chaîne": ("Chain", "动画链", "Цепочка"),
    "Liste « {} » : {} animations": ("List “{}”: {} animations", "列表「{}」：{} 个动画", "Список «{}»: {} анимаций"),
    "Dossier des relevés du traceur": ("Tracer records folder", "追踪记录文件夹", "Папка записей трассировщика"),
    "Dossier des relevés du traceur (PC)": ("Tracer records folder (PC)", "追踪记录文件夹（电脑）", "Папка записей трассировщика (ПК)"),
    # remplacer une chaîne
    "Remplacer une chaîne (liste « {} »)…": ("Replace a chain (list “{}”)…", "替换一条动画链（列表「{}」）…", "Заменить цепочку (список «{}»)…"),
    "Morceaux remplacés, dans l'ordre de la liste « {} » :": ("Pieces replaced, in the order of the list “{}”:", "按列表「{}」的顺序替换的片段：", "Заменяемые части, в порядке списка «{}»:"),
    "Coupes aux {} marqueurs de la timeline": ("Cuts at the {} timeline markers", "在时间轴的 {} 个标记处切分", "Разрезы по {} маркерам таймлайна"),
    "Coupes au prorata des durées du jeu (ou pose {} marqueurs)": ("Cuts in proportion to the game's durations (or place {} markers)", "按游戏中的时长比例切分（或放置 {} 个标记）", "Разрезы пропорционально длительностям игры (или поставьте {} маркеров)"),
    "La liste est vide": ("The list is empty", "列表为空", "Список пуст"),
    "Une animation est deux fois dans la liste": ("An animation is twice in the list", "列表中有重复的动画", "Анимация дважды в списке"),
    "{} n'est pas une animation de ce jeu": ("{} is not an animation of this game", "{} 不是这个游戏的动画", "{} — не анимация этой игры"),
    "Envoi de {} en {} morceaux…": ("Sending {} in {} pieces…", "正在分 {1} 段发送 {0}…", "Отправка {} в {} частях…"),
    "aucun os en commun avec {}": ("no bone in common with {}", "与 {} 没有共同的骨骼", "нет общих костей с {}"),
    "{} morceaux (images {})": ("{} pieces (frames {})", "{} 段（帧 {}）", "{} частей (кадры {})"),
    # bibliothèque hors jeu
    "Bibliothèque (hors jeu)": ("Library (outside any game)", "资料库（不属于任何游戏）", "Библиотека (вне игр)"),
    "Mettre l'ouverte dans la bibliothèque…": ("Put the open one in the library…", "将打开的动画放入资料库…", "Поместить открытую в библиотеку…"),
    "Liste (existante ou nouvelle) :": ("List (existing or new):", "列表（已有或新建）：", "Список (существующий или новый):"),
    "Donne un nom de liste": ("Give a list name", "请输入列表名称", "Укажите имя списка"),
    "{} mise dans la bibliothèque ({})": ("{} put in the library ({})", "{} 已放入资料库（{}）", "{} помещена в библиотеку ({})"),
    "Ouvre-la, choisis le jeu, puis « Remplacer une autre… »": ("Open it, pick the game, then “Replace another…”", "打开它，选择游戏，然后点「替换另一个…」", "Откройте её, выберите игру, затем «Заменить другую…»"),
    "Aucune liste": ("No list", "没有列表", "Нет списков"),
    "Ma bibliothèque": ("My library", "我的资料库", "Моя библиотека"),
    # panneau
    "Récupérer la liste des animations": ("Fetch the animation list", "获取动画列表", "Получить список анимаций"),
    "Chercher": ("Search", "搜索", "Поиск"),
    "Un ou plusieurs mots du nom de l'animation": ("One or more words from the animation name", "动画名称中的一个或多个词", "Одно или несколько слов из названия анимации"),
    "Seulement celles qui s'ouvrent": ("Only those that open", "仅显示可打开的", "Только открывающиеся"),
    "Cacher les animations que le moteur ne sait pas encore décoder": ("Hide animations the engine cannot decode yet", "隐藏引擎尚无法解码的动画", "Скрыть анимации, которые движок пока не умеет декодировать"),
    "Entité": ("Entity", "实体", "Сущность"),
    "Catégorie": ("Category", "类别", "Категория"),
    "Toutes les entités": ("All entities", "所有实体", "Все сущности"),
    "Toutes les catégories": ("All categories", "所有类别", "Все категории"),
    "Ouvrir l'animation": ("Open the animation", "打开动画", "Открыть анимацию"),
    "Langue": ("Language", "语言", "Язык"),
    "Enregistrer le JSON…": ("Save JSON…", "保存 JSON…", "Сохранить JSON…"),
    "Enregistrer le JSON": ("Save JSON", "保存 JSON", "Сохранить JSON"),
    "Enregistré : {}": ("Saved: {}", "已保存：{}", "Сохранено: {}"),
    "Aucune animation AC ouverte sur l'armature": ("No AC animation open on the armature", "骨架上没有打开的 AC 动画", "На арматуре не открыта анимация AC"),
    "Double-clique pour enregistrer": ("Double-click to save", "双击以保存", "Дважды щёлкните, чтобы сохранить"),
    "Envoyer au jeu": ("Send to game", "发送到游戏", "Отправить в игру"),
    "Rétablir le jeu": ("Restore game", "恢复游戏", "Восстановить игру"),
    "Envoi de {} au jeu…": ("Sending {} to the game…", "正在将 {} 发送到游戏…", "Отправка {} в игру…"),
    "Posé dans le jeu": ("Placed in the game", "已放入游戏", "Помещено в игру"),
    "Rétablissement du jeu…": ("Restoring the game…", "正在恢复游戏…", "Восстановление игры…"),
    "Remplacer une autre…": ("Replace another…", "替换另一个…", "Заменить другую…"),
    "Vider le patch_02": ("Empty patch_02", "清空 patch_02", "Очистить patch_02"),
    "Animation à remplacer dans le jeu :": ("Animation to replace in the game:", "要在游戏中替换的动画：", "Анимация для замены в игре:"),
    "Choisis une animation de la liste": ("Pick an animation from the list", "请从列表中选择一个动画", "Выберите анимацию из списка"),
    "Envoi de {} à la place de {}…": ("Sending {} in place of {}…", "正在用 {} 替换 {}…", "Отправка {} вместо {}…"),
    "aucun os en commun entre les deux animations": ("no bones in common between the two animations", "两个动画没有共同的骨骼", "у двух анимаций нет общих костей"),
    "Vidage du patch_02…": ("Emptying patch_02…", "正在清空 patch_02…", "Очистка patch_02…"),
    "Toutes les animations": ("All animations", "所有动画", "Все анимации"),
    "Ma liste": ("My list", "我的列表", "Мой список"),
    "Nom vide ou déjà pris": ("Name empty or already taken", "名称为空或已被使用", "Имя пустое или уже занято"),
    "{} retirée de la liste": ("{} removed from the list", "已从列表中移除 {}", "{} удалена из списка"),
    "{} ajoutée à la liste": ("{} added to the list", "已将 {} 添加到列表", "{} добавлена в список"),
    "format non reconnu": ("unrecognised format", "无法识别的格式", "неизвестный формат"),
    "{} JSON importés": ("{} JSON imported", "已导入 {} 个 JSON", "Импортировано JSON: {}"),
    "refusés : {}": ("rejected: {}", "已拒绝：{}", "отклонены: {}"),
    "JSON importé": ("Imported JSON", "导入的 JSON", "Импортированный JSON"),
    "Ajouter / retirer l'ouverte": ("Add / remove the open one", "添加 / 移除当前动画", "Добавить / убрать открытую"),
    "Importer des JSON…": ("Import JSON…", "导入 JSON…", "Импорт JSON…"),
    # messages
    "Chargement…": ("Loading…", "加载中…", "Загрузка…"),
    "Chargement de {}…": ("Loading {}…", "正在加载 {}…", "Загрузка {}…"),
    "Récupération de la liste…": ("Fetching the list…", "正在获取列表…", "Получение списка…"),
    "Un chargement est déjà en cours": ("A load is already in progress", "已有加载正在进行", "Загрузка уже выполняется"),
    "Erreur : {}": ("Error: {}", "错误：{}", "Ошибка: {}"),
    "{} animations, dont {} qui s'ouvrent": ("{} animations, {} of which open", "{} 个动画，其中 {} 个可打开", "Анимаций: {}, открываются: {}"),
    "le moteur n'a pas produit de JSON": ("the engine produced no JSON", "引擎未生成 JSON", "движок не создал JSON"),
    "{} rotations, {} positions": ("{} rotations, {} positions", "{} 个旋转，{} 个位置", "вращений: {}, позиций: {}"),
    ", {} charnières (lecture seule)": (", {} hinges (read-only)", "，{} 个铰链（只读）", ", шарниров: {} (только чтение)"),
    ", {} pistes non décodées": (", {} undecoded tracks", "，{} 条轨道未解码", ", не декодировано дорожек: {}"),
    ", déplacement sur l'objet": (", root motion on the object", "，位移在对象上", ", перемещение на объекте"),
    # préférences
    "Moteur": ("Engine", "引擎", "Движок"),
    "Sur un PC (SSH)": ("On a PC (SSH)", "在一台 PC 上 (SSH)", "На ПК (SSH)"),
    "Le moteur et le jeu sont sur un PC Windows ; le dossier de travail est copié ici": ("The engine and the game are on a Windows PC; the work folder is copied here", "引擎和游戏位于 Windows PC 上；工作文件夹会复制到这里", "Движок и игра на ПК с Windows; рабочая папка копируется сюда"),
    "Sur cette machine": ("On this machine", "在本机", "На этом компьютере"),
    "Le moteur et le jeu sont sur cette machine": ("The engine and the game are on this machine", "引擎和游戏都在本机", "Движок и игра на этом компьютере"),
    "Dossier de travail (ici)": ("Work folder (here)", "工作文件夹（本机）", "Рабочая папка (здесь)"),
    "Dossier des modules": ("Modules folder", "模块文件夹", "Папка модулей"),
    "Dossier du jeu": ("Game folder", "游戏文件夹", "Папка игры"),
    "PC (adresse)": ("PC (address)", "PC（地址）", "ПК (адрес)"),
    "Utilisateur SSH": ("SSH user", "SSH 用户", "Пользователь SSH"),
    "Clé SSH": ("SSH key", "SSH 密钥", "Ключ SSH"),
    "Alias de clé d'hôte (facultatif)": ("Host key alias (optional)", "主机密钥别名（可选）", "Псевдоним ключа хоста (необязательно)"),
    "Dossier de travail (PC)": ("Work folder (PC)", "工作文件夹（PC）", "Рабочая папка (ПК)"),
    "Dossier des modules (PC)": ("Modules folder (PC)", "模块文件夹（PC）", "Папка модулей (ПК)"),
    # entités
    "Animal": ("Animal", "动物", "Животное"),
    "Basim (joueur)": ("Basim (player)", "巴辛（玩家）", "Басим (игрок)"),
    "Boss / surnaturel": ("Boss / supernatural", "首领 / 超自然", "Босс / сверхъестественное"),
    "Cavalier": ("Rider", "骑手", "Всадник"),
    "Monture": ("Mount", "坐骑", "Ездовое животное"),
    "Cinématique": ("Cutscene", "过场动画", "Кат-сцена"),
    "Combattant (joueur ou PNJ)": ("Fighter (player or NPC)", "战斗者（玩家或 NPC）", "Боец (игрок или NPC)"),
    "Humain (indéterminé)": ("Human (unspecified)", "人类（未确定）", "Человек (не определено)"),
    "Layla": ("Layla", "蕾拉", "Лейла"),
    "Personnage (dialogue/gestuelle)": ("Character (dialogue/gestures)", "角色（对话/手势）", "Персонаж (диалог/жесты)"),
    "PNJ": ("NPC", "NPC", "NPC"),
    "PNJ passager (monture)": ("Passenger NPC (mount)", "乘客 NPC（坐骑）", "NPC-пассажир (ездовое животное)"),
    "PNJ spectateur": ("Spectator NPC", "围观 NPC", "NPC-зритель"),
    "chameau": ("camel", "骆驼", "верблюд"), "cheval": ("horse", "马", "лошадь"), "monture": ("mount", "坐骑", "ездовое животное"),
    "camel": ("camel", "骆驼", "верблюд"), "horse": ("horse", "马", "лошадь"), "cat": ("cat", "猫", "кошка"),
    "deer": ("deer", "鹿", "олень"), "donkey": ("donkey", "驴", "осёл"), "eagle": ("eagle", "鹰", "орёл"),
    "gazelle": ("gazelle", "瞪羚", "газель"), "raven": ("raven", "渡鸦", "ворон"),
    # catégories
    "Autre": ("Other", "其他", "Другое"),
    "Combat": ("Combat", "战斗", "Бой"),
    "Arc / tir": ("Bow / shooting", "弓 / 射击", "Лук / стрельба"),
    "Assassinat": ("Assassination", "刺杀", "Убийство"),
    "Attaque / général": ("Attack / general", "攻击 / 通用", "Атака / общее"),
    "Parade / esquive": ("Parry / dodge", "格挡 / 闪避", "Парирование / уклонение"),
    "Réaction / blessure": ("Reaction / hurt", "受击 / 受伤", "Реакция / ранение"),
    "Comportement animal": ("Animal behaviour", "动物行为", "Поведение животных"),
    "Déplacement": ("Locomotion", "移动", "Передвижение"),
    "Dialogue / gestuelle": ("Dialogue / gestures", "对话 / 手势", "Диалог / жесты"),
    "Infiltration": ("Stealth", "潜行", "Скрытность"),
    "Interaction / objets": ("Interaction / objects", "交互 / 物品", "Взаимодействие / предметы"),
    "Nage": ("Swimming", "游泳", "Плавание"),
    "Parkour": ("Parkour", "跑酷", "Паркур"),
    "Escalade / suspension": ("Climbing / hanging", "攀爬 / 悬挂", "Лазание / вис"),
    "Franchissement": ("Traversal", "越障", "Преодоление препятствий"),
    "Saut / chute / réception": ("Jump / fall / landing", "跳跃 / 坠落 / 落地", "Прыжок / падение / приземление"),
    "Réactions / émotions": ("Reactions / emotions", "反应 / 情绪", "Реакции / эмоции"),
    "Vie quotidienne (PNJ)": ("Daily life (NPC)", "日常生活（NPC）", "Повседневная жизнь (NPC)"),
}

_INDICE = {"en": 0, "zh": 1, "ru": 2}


def langue():
    try:
        choix = bpy.context.preferences.addons[__package__].preferences.langue
    except (KeyError, AttributeError):
        choix = "AUTO"
    if choix != "AUTO":
        return choix
    loc = (bpy.app.translations.locale or "")
    if not bpy.context.preferences.view.use_translate_interface:
        loc = "en"
    for code in ("fr", "zh", "ru"):
        if loc.startswith(code):
            return code
    return "en"


def _(texte, *args):
    """Traduit un texte français (avec {} éventuels) dans la langue choisie."""
    l = langue()
    if l != "fr" and texte in T:
        texte = T[texte][_INDICE[l]]
    return texte.format(*args) if args else texte


def classe(texte):
    """Traduit une entité ou une catégorie composée : « Parkour / Escalade / suspension », « Cavalier (cheval) »."""
    if langue() == "fr" or not texte:
        return texte
    if texte in T:
        return _(texte)
    m = re.fullmatch(r"(.+?) \((.+)\)", texte)
    if m:
        return f"{classe(m.group(1))} ({classe(m.group(2))})"
    if " / " in texte:
        tete, reste = texte.split(" / ", 1)
        return f"{_(tete)} / {classe(reste)}"
    return texte
