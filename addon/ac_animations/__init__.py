"""AC Animations — add-on Blender (J1 : liste des animations, ouverture sur le squelette).

L'add-on ne touche jamais au jeu : il lit le dossier de travail (index.tsv, squelette.json,
animations/*.json) et appelle le moteur `acanim`, en local ou sur un PC par SSH.
"""
bl_info = {
    "name": "AC Animations",
    "author": "AC Animations",
    "version": (0, 2, 0),
    "blender": (4, 2, 0),
    "location": "Vue 3D > barre latérale (N) > AC Animations",
    "description": "Ouvrir, modifier et échanger les animations des Assassin's Creed dans Blender",
    "category": "Animation",
}

import json
import os
import re
import subprocess
import threading
import time

import bpy
from bpy_extras.io_utils import ExportHelper, ImportHelper
from bpy.props import BoolProperty, CollectionProperty, EnumProperty, IntProperty, StringProperty

from . import importer, jeux

from .traductions import LANGUES, _, classe

# AC1 manque : son squelette n'est pas encore lu correctement par le moteur.
JEUX = [("mirage", "Mirage", ""), ("valhalla", "Valhalla", ""), ("origins", "Origins", ""),
        ("unity", "Unity", ""), ("ac3", "Assassin's Creed III", ""), ("revelations", "Revelations", ""),
        ("brotherhood", "Brotherhood", "")]


def jeu_actif():
    try:
        return bpy.context.scene.acanim_jeu
    except AttributeError:
        return "mirage"


def nom_dossier(jeu):
    """Dossier de travail d'un jeu : « travail » pour Mirage, « travail-<jeu> » pour les autres."""
    return "travail" if jeu == "mirage" else "travail-" + jeu


def _base(chemin, sep):
    """Dossier qui contient les dossiers de travail (accepte un ancien réglage qui désignait un dossier de travail)."""
    c = chemin.rstrip("\\/")
    fin = c.replace("\\", "/").rsplit("/", 1)[-1]
    return c.rsplit(sep, 1)[0] if fin.lower().startswith("travail") and sep in c else c


def travail_de(jeu):
    return os.path.join(_base(os.path.expanduser(prefs().travail), os.sep), nom_dossier(jeu))


def pc_travail_de(jeu):
    return _base(prefs().pc_travail, "\\") + "\\" + nom_dossier(jeu)


def profil_de(jeu):
    return jeux.PROFILS.get(jeu, jeux.mirage)


def nom_armature():
    """Nom de l'armature du jeu choisi (Basim pour Mirage, Arno pour Unity, Ezio…)."""
    return profil_de(jeu_actif()).ARMATURE


def armature_ouverte():
    """Armature qui porte l'animation ouverte : l'armature active si elle en porte une, sinon celle du jeu choisi.
    Elle peut venir d'un autre jeu que celui choisi (ouverte dans Unity, à mettre dans Brotherhood)."""
    for obj in (bpy.context.view_layer.objects.active if bpy.context.view_layer else None, bpy.data.objects.get(nom_armature())):
        a = obj.animation_data.action if obj and obj.type == "ARMATURE" and obj.animation_data else None
        if a is not None and "acanim_json" in a:
            return obj
    return None


def squelette_de(obj):
    """Squelette (squelette.json) du jeu d'où vient l'armature."""
    with open(os.path.join(travail_de(obj.get("acanim_jeu", jeu_actif())), "squelette.json"), encoding="utf-8") as f:
        return json.load(f)


# ---------------------------------------------------------------- réglages

class Preferences(bpy.types.AddonPreferences):
    bl_idname = __package__

    langue: EnumProperty(name="Langue", items=LANGUES, default="AUTO")
    mode: EnumProperty(name="Moteur", items=[
        ("SSH", "Sur un PC (SSH)", "Le moteur et le jeu sont sur un PC Windows ; le dossier de travail est copié ici"),
        ("LOCAL", "Sur cette machine", "Le moteur et le jeu sont sur cette machine"),
    ], default="SSH")
    travail: StringProperty(name="Dossier des dossiers de travail (ici)", subtype="DIR_PATH",
                            default=os.path.join(os.path.expanduser("~"), "Documents", "ACAnimations"))
    acanim: StringProperty(name="Dossier des modules", subtype="DIR_PATH", default="",
                           description="Dossier qui contient acanim-extraire et acanim-replacer")
    jeu: StringProperty(name="Dossier des jeux (si le moteur ne les trouve pas)", subtype="DIR_PATH",
                        default=r"C:\Program Files (x86)\Ubisoft\Ubisoft Game Launcher\games")
    hote: StringProperty(name="PC (adresse)", default="")
    utilisateur: StringProperty(name="Utilisateur SSH", default="")
    cle: StringProperty(name="Clé SSH", subtype="FILE_PATH", default="")
    alias_cle: StringProperty(name="Alias de clé d'hôte (facultatif)", default="")
    pc_travail: StringProperty(name="Dossier des dossiers de travail (PC)", default=r"C:\ACAnimations")
    pc_acanim: StringProperty(name="Dossier des modules (PC)",
                              default=r"C:\ACAnimations\modules")
    releves: StringProperty(name="Dossier des relevés du traceur", subtype="DIR_PATH",
                            default=os.path.join(os.path.expanduser("~"), "Documents", "ACAnimations"))
    pc_releves: StringProperty(name="Dossier des relevés du traceur (PC)", default="")

    def draw(self, context):
        l = self.layout
        l.prop(self, "langue", text=_("Langue"))
        l.prop(self, "mode", text=_("Moteur"))
        props = ["travail"] + (["acanim", "jeu", "releves"] if self.mode == "LOCAL"
                               else ["hote", "utilisateur", "cle", "alias_cle", "pc_travail", "pc_acanim", "jeu", "pc_releves"])
        for p in props:
            l.prop(self, p, text=_(self.bl_rna.properties[p].name))


def prefs():
    return bpy.context.preferences.addons[__package__].preferences


def travail():
    return travail_de(jeu_actif())


def nom_fichier(nom, ident):
    """Même règle que le moteur (nom_fichier dans main.rs)."""
    propre = re.sub(r"[^A-Za-z0-9_.\-]", "_", nom)
    return propre or ident.removeprefix("0x")


# ---------------------------------------------------------------- moteur (local ou SSH)

def _ssh_base(p):
    o = []
    if p.cle: o += ["-i", os.path.expanduser(p.cle)]
    if p.alias_cle: o += ["-o", "HostKeyAlias=" + p.alias_cle]
    o += ["-o", "BatchMode=yes", "-o", "ConnectTimeout=10"]
    return o


def _cible(p):
    return (p.utilisateur + "@" if p.utilisateur else "") + p.hote


def _lancer(cmd):
    r = subprocess.run(cmd, capture_output=True, text=True, encoding="utf-8", errors="replace")
    if r.returncode != 0:
        raise RuntimeError(((r.stdout or "") + (r.stderr or "")).strip()[-600:] or "échec de la commande")
    return r.stdout


def _administrateur():
    try:
        import ctypes
        return bool(ctypes.windll.shell32.IsUserAnAdmin())
    except Exception:  # noqa: BLE001
        return False


def _lancer_administrateur(cmd):
    """Windows : les jeux sont dans « Program Files », où écrire demande les droits d'administrateur. On lance la
    commande par un petit .bat avec « Exécuter en tant qu'administrateur » (Windows demande l'autorisation),
    sa sortie dans un fichier qu'on relit ensuite."""
    import tempfile
    d = tempfile.mkdtemp(prefix="acanim-")
    sortie, bat = os.path.join(d, "sortie.txt"), os.path.join(d, "lancer.bat")
    ligne = subprocess.list2cmdline(cmd)
    with open(bat, "w", encoding="utf-8") as f:  # lu en UTF-8 après « chcp 65001 »
        f.write("@echo off\r\nchcp 65001 >nul\r\n" + ligne + ' > "' + sortie + '" 2>&1\r\n>"' + sortie + '.code" echo %ERRORLEVEL%\r\n')
    ps = ("$p = Start-Process -FilePath '" + bat.replace("'", "''") + "' -Verb RunAs -Wait -WindowStyle Hidden -PassThru; exit 0")
    r = subprocess.run(["powershell", "-NoProfile", "-Command", ps], capture_output=True, text=True, creationflags=0x08000000)
    if not os.path.exists(sortie + ".code"):
        raise RuntimeError(_("autorisation de Windows refusée : rien n'a été écrit dans le jeu") + ((" — " + r.stderr.strip()[-200:]) if r.stderr.strip() else ""))
    with open(sortie, encoding="utf-8", errors="replace") as f:
        texte = f.read()
    with open(sortie + ".code", encoding="utf-8", errors="replace") as f:
        code = f.read().strip()
    if code != "0":
        raise RuntimeError(texte.strip()[-600:] or _("échec de la commande"))
    return texte


def moteur(*args):
    """Lance le module qui fait cette commande : acanim-replacer (replacer, vider, retablir) ou acanim-extraire."""
    p = prefs()
    prog = "acanim-replacer" if args[0] in ("replacer", "vider", "retablir") else "acanim-extraire"
    if p.mode == "LOCAL":
        dossier = bpy.path.abspath(p.acanim)
        if dossier.lower().endswith((".exe", "acanim")):  # ancien réglage : chemin du programme
            dossier = os.path.dirname(dossier)
        exe = os.path.join(dossier, prog + (".exe" if os.name == "nt" else ""))
        if prog == "acanim-replacer" and os.name == "nt" and not _administrateur():
            return _lancer_administrateur([exe, *args])
        return _lancer([exe, *args])
    q = lambda s: '"' + s + '"'
    dossier = p.pc_acanim.rstrip("\\/")
    if dossier.lower().endswith(".exe"):
        dossier = dossier.rsplit("\\", 1)[0]
    distante = " ".join([q(dossier + "\\" + prog + ".exe")] + [q(a) for a in args])
    return _lancer(["ssh", *_ssh_base(p), _cible(p), distante])


TITRES_DOSSIERS = {"mirage": "Assassin's Creed Mirage", "valhalla": "Assassin's Creed Valhalla", "origins": "Assassin's Creed Origins",
                   "unity": "Assassin's Creed Unity", "ac3": "Assassin's Creed III Remastered",
                   "revelations": "Assassin's Creed Revelations", "brotherhood": "Assassin's Creed Brotherhood",
                   "ac1": "Assassin's Creed"}


def dossier_jeu(jeu):
    """Dossier d'installation du jeu : trouvé par le moteur (acanim-extraire dossiers, gardé dans dossiers.json),
    sinon « Dossier des jeux » + nom habituel du dossier."""
    chemin = os.path.join(_base(os.path.expanduser(prefs().travail), os.sep), "dossiers.json")
    try:
        with open(chemin, encoding="utf-8") as f:
            connus = json.load(f)
    except (OSError, ValueError):
        connus = {}
    if jeu not in connus:
        try:
            for l in moteur("dossiers").splitlines():
                if "\t" in l:
                    n, d = l.split("\t", 1); connus[n] = d.strip().rstrip("/\\")
            os.makedirs(os.path.dirname(chemin), exist_ok=True)
            with open(chemin, "w", encoding="utf-8") as f:
                json.dump(connus, f, ensure_ascii=False, indent=1)
        except RuntimeError:
            pass
    if jeu in connus:
        return connus[jeu]
    sep = "\\" if prefs().mode == "SSH" or os.name == "nt" else os.sep
    return prefs().jeu.rstrip("\\/") + sep + TITRES_DOSSIERS.get(jeu, jeu)


def jeu_et_travail(j=None):
    p, j = prefs(), j or jeu_actif()
    return (dossier_jeu(j), travail_de(j) if p.mode == "LOCAL" else pc_travail_de(j))


def rapatrier(relatifs, jeu=None):
    """Copie des fichiers du dossier de travail du PC vers celui d'ici (mode SSH)."""
    p, jeu = prefs(), jeu or jeu_actif()
    if p.mode == "LOCAL":
        return
    for rel in relatifs:
        dest = os.path.join(travail_de(jeu), rel)
        os.makedirs(os.path.dirname(dest), exist_ok=True)
        source = pc_travail_de(jeu).replace("\\", "/") + "/" + rel
        _lancer(["scp", "-q", *_ssh_base(p), _cible(p) + ":" + source, dest])


def envoyer(relatifs):
    """Copie des fichiers du dossier de travail d'ici vers celui du PC (mode SSH)."""
    p = prefs()
    if p.mode == "LOCAL":
        return
    for rel in relatifs:
        cible = pc_travail_de(jeu_actif()).replace("\\", "/") + "/" + rel
        _lancer(["scp", "-q", *_ssh_base(p), os.path.join(travail(), rel), _cible(p) + ":" + cible])


# ---------------------------------------------------------------- liste

# ---------------------------------------------------------------- listes personnelles (listes.json)

IMPORTEE = "importée"  # valeur de Ligne.forge pour un JSON importé


def _chemin_listes():
    return os.path.join(travail(), "listes.json")


def lire_listes():
    try:
        with open(_chemin_listes(), encoding="utf-8") as f:
            d = json.load(f)
    except (OSError, ValueError):
        d = {}
    d.setdefault("Listes", {}); d.setdefault("Importees", {})
    return d


def ecrire_listes(d):
    os.makedirs(travail(), exist_ok=True)
    with open(_chemin_listes(), "w", encoding="utf-8") as f:
        json.dump(d, f, ensure_ascii=False, indent=1)


def _choix_listes(self, context):
    _AFFICHES["listes"] = [("TOUT", _("Toutes les animations"), "")] + [(n, n, "") for n in sorted(lire_listes()["Listes"])]
    return _AFFICHES["listes"]


_DANS_JEU = set()


def charger_jeu():
    """jeu.json (moteur) : animations actuellement dans DataPC_extra_patch_02.forge."""
    _DANS_JEU.clear()
    try:
        with open(os.path.join(travail(), "jeu.json"), encoding="utf-8") as f:
            _DANS_JEU.update(json.load(f).get("Remplacees", []))
    except (OSError, ValueError):
        pass


def rapatrier_jeu():
    p = prefs()
    if p.mode != "LOCAL":
        try:
            rapatrier(["jeu.json"])
        except RuntimeError:  # pas encore de jeu.json sur le PC
            try:
                os.remove(os.path.join(travail(), "jeu.json"))
            except OSError:
                pass
    charger_jeu()


class Ligne(bpy.types.PropertyGroup):
    nom: StringProperty()
    ident: StringProperty()
    forge: StringProperty()
    decodable: BoolProperty(default=True)
    entite: StringProperty()
    categorie: StringProperty()


_CHOIX = {"entite": [("TOUT", "Toutes les entités", "")], "categorie": [("TOUT", "Toutes les catégories", "")]}


_AFFICHES = {}


def _choix(cle):
    def items(self, context):
        tout = _("Toutes les entités") if cle == "entite" else _("Toutes les catégories")
        if len(_CHOIX[cle]) == 1 and context and context.scene:
            # Après un rechargement de l'add-on, la liste est encore dans la scène mais pas les choix : on les refait.
            valeurs = sorted({getattr(e, cle) for e in context.scene.acanim_liste} - {""})
            _CHOIX[cle] = [_CHOIX[cle][0]] + [(v, v, "") for v in valeurs]
        _AFFICHES[cle] = [("TOUT", tout, "")] + [(v, classe(v), "") for v, _n, _d in _CHOIX[cle][1:]]
        return _AFFICHES[cle]
    return items


def charger_classement(liste):
    """classement.tsv (classer.py, d'après les noms) : entité et catégorie de chaque animation."""
    from . import classer
    m, c = os.path.join(travail(), "mesure.tsv"), os.path.join(travail(), "classement.tsv")
    if os.path.exists(m) and (not os.path.exists(c) or os.path.getmtime(c) < os.path.getmtime(m)):
        classer.main(travail())
    if not os.path.exists(c):
        return
    cl = {}
    with open(c, encoding="utf-8") as f:
        next(f, None)
        for l in f:
            x = l.rstrip("\n").split("\t")
            if len(x) >= 4:
                cl[x[0]] = (x[1], x[2] + (" / " + x[3] if x[3] else ""))
    for e in liste:
        e.entite, e.categorie = cl.get(e.nom, ("", ""))
    for cle, i in (("entite", 0), ("categorie", 1)):
        valeurs = sorted({v[i] for v in cl.values()})
        _CHOIX[cle] = [_CHOIX[cle][0]] + [(v, v, "") for v in valeurs]


def charger_index(scene):
    chemin = os.path.join(travail(), "index.tsv")
    lignes = []
    with open(chemin, encoding="utf-8", errors="replace") as f:
        next(f, None)
        for l in f:
            c = l.rstrip("\n").split("\t")
            if len(c) >= 3 and c[2]:
                lignes.append((c[2], c[1], c[0]))
    lignes.sort(key=lambda x: x[0].lower())
    # mesure.tsv (acanim mesurer) : animations que le moteur sait décoder.
    etats = {}
    m = os.path.join(travail(), "mesure.tsv")
    if os.path.exists(m):
        with open(m, encoding="utf-8", errors="replace") as f:
            next(f, None)
            for l in f:
                c = l.rstrip("\n").split("\t")
                if len(c) >= 2:
                    etats[c[0]] = c[1].startswith("ok")
    liste = scene.acanim_liste
    liste.clear()
    for nom, ident, forge in lignes:
        e = liste.add(); e.name = nom; e.nom = nom; e.ident = ident; e.forge = forge; e.decodable = etats.get(nom, True)
    charger_classement(liste)
    for nom in sorted(lire_listes()["Importees"]):
        e = liste.add(); e.name = nom; e.nom = nom; e.forge = IMPORTEE; e.decodable = True
        e.entite, e.categorie = _("JSON importé"), _("JSON importé")
    charger_jeu()
    return len(lignes), sum(e.decodable for e in liste)


class ACANIM_UL_liste(bpy.types.UIList):
    def draw_item(self, context, layout, data, item, icon, active_data, active_propname, index):
        local = item.forge == IMPORTEE or os.path.exists(os.path.join(travail(), "animations", nom_fichier(item.nom, item.ident) + ".json"))
        layout.enabled = item.decodable
        icone = "CHECKMARK" if local else ("IMPORT" if item.decodable else "ERROR")
        r = layout.row(align=True)
        op = r.operator("acanim.ouvrir", text=item.nom, icon=icone, emboss=True)
        op.nom = item.nom
        op.ident = item.ident
        # dans DataPC_extra_patch_02.forge (remplacée dans le jeu) ou non
        r.label(text="", icon="PACKAGE" if nom_fichier(item.nom, item.ident) in _DANS_JEU else "BLANK1")

    def filter_items(self, context, data, propname):
        items = getattr(data, propname)
        mots = (context.scene.acanim_filtre + " " + self.filter_name).lower().split()
        sc = context.scene
        seules = sc.acanim_seulement_decodables
        ent, cat = sc.acanim_entite, sc.acanim_categorie
        perso = None if sc.acanim_liste_perso in ("", "TOUT") else set(lire_listes()["Listes"].get(sc.acanim_liste_perso, []))
        if not mots and not seules and ent == "TOUT" and cat == "TOUT" and perso is None:
            return [], []
        drapeaux = [self.bitflag_filter_item if all(m in it.nom.lower() for m in mots) and (it.decodable or not seules)
                    and ent in ("TOUT", it.entite) and cat in ("TOUT", it.categorie)
                    and (perso is None or it.nom in perso) else 0
                    for it in items]
        return drapeaux, []


# ---------------------------------------------------------------- tâches en arrière-plan

_etat = {"fil": None, "erreur": None, "resultat": None}


class TacheModale:
    """Lance `travailler()` dans un fil, puis `finir()` dans Blender quand c'est fait."""
    _timer = None
    message = ""

    def execute(self, context):
        if _etat["fil"] and _etat["fil"].is_alive():
            self.report({"WARNING"}, _("Un chargement est déjà en cours"))
            return {"CANCELLED"}
        _etat.update(erreur=None, resultat=None)
        context.scene.acanim_statut = self.message or _("Chargement…")

        def corps():
            try:
                _etat["resultat"] = self.travailler()
            except Exception as e:  # noqa: BLE001 - message montré à l'utilisateur
                _etat["erreur"] = str(e)
        _etat["fil"] = threading.Thread(target=corps, daemon=True)
        _etat["fil"].start()
        self._timer = context.window_manager.event_timer_add(0.2, window=context.window)
        context.window_manager.modal_handler_add(self)
        return {"RUNNING_MODAL"}

    def modal(self, context, event):
        if event.type != "TIMER" or _etat["fil"].is_alive():
            return {"PASS_THROUGH"}
        context.window_manager.event_timer_remove(self._timer)
        if _etat["erreur"]:
            context.scene.acanim_statut = _("Erreur : {}", _etat["erreur"].splitlines()[-1][:200])
            self.report({"ERROR"}, _etat["erreur"])
            return {"CANCELLED"}
        try:
            context.scene.acanim_statut = self.finir(context, _etat["resultat"])
        except Exception as e:  # noqa: BLE001
            context.scene.acanim_statut = _("Erreur : {}", str(e)[:200])
            self.report({"ERROR"}, str(e))
            return {"CANCELLED"}
        for a in context.screen.areas:
            a.tag_redraw()
        return {"FINISHED"}


class ACANIM_OT_liste(TacheModale, bpy.types.Operator):
    """Récupère la liste des animations du jeu et le squelette"""
    bl_idname = "acanim.liste"
    bl_label = "Récupérer la liste des animations"
    message = ""

    def execute(self, context):
        self.message = _("Récupération de la liste…")
        return TacheModale.execute(self, context)

    def travailler(self):
        jeu, trav = jeu_et_travail()
        local = os.path.join(travail(), "index.tsv")
        if prefs().mode == "LOCAL":
            if not os.path.exists(local):
                moteur("indexer", jeu, trav)
            if not os.path.exists(os.path.join(travail(), "squelette.json")):
                moteur("squelette", jeu, trav)
        else:
            moteur("squelette", jeu, trav)
            try:
                rapatrier(["index.tsv"])
            except RuntimeError:  # jeu jamais indexé sur le PC : une fois, quelques minutes
                moteur("indexer", jeu, trav)
                rapatrier(["index.tsv"])
            rapatrier(["squelette.json"])
            rapatrier_jeu()
            try:
                rapatrier(["mesure.tsv"])
            except RuntimeError:
                pass

    def finir(self, context, _):
        n, ok = charger_index(context.scene)
        return _("{} animations, dont {} qui s'ouvrent", n, ok)


class ACANIM_OT_ouvrir(TacheModale, bpy.types.Operator):
    """Extrait cette animation si besoin et l'ouvre sur le personnage du jeu"""
    bl_idname = "acanim.ouvrir"
    bl_label = "Ouvrir l'animation"
    nom: StringProperty()
    ident: StringProperty()

    def execute(self, context):
        self.message = _("Chargement de {}…", self.nom)
        return TacheModale.execute(self, context)

    def travailler(self):
        rel = lire_listes()["Importees"].get(self.nom) if not self.ident else None
        rel = rel or "animations/" + nom_fichier(self.nom, self.ident) + ".json"
        chemin = os.path.join(travail(), rel)
        if not os.path.exists(os.path.join(travail(), "squelette.json")):
            jeu, trav = jeu_et_travail()
            moteur("squelette", jeu, trav)
            rapatrier(["squelette.json"])
        if not os.path.exists(chemin):
            jeu, trav = jeu_et_travail()
            # Le moteur écrit le JSON même si l'aller-retour diffère ; il n'en écrit pas si l'animation n'est pas décodée.
            erreur = None
            try:
                moteur("extraire", jeu, trav, self.ident)
            except RuntimeError as e:
                erreur = e
            try:
                rapatrier([rel])
            except RuntimeError:
                pass
            if not os.path.exists(chemin):
                raise erreur or RuntimeError(_("le moteur n'a pas produit de JSON"))
        with open(chemin, encoding="utf-8") as f:
            anim = json.load(f)
        with open(os.path.join(travail(), "squelette.json"), encoding="utf-8") as f:
            sq = json.load(f)
        return anim, sq

    def finir(self, context, res):
        anim, sq = res
        bilan = importer.ouvrir(context, sq, anim, nom_armature())
        obj = bpy.data.objects.get(nom_armature())
        if obj:
            obj["acanim_jeu"] = jeu_actif()
        return f"{anim.get('Name', self.nom)} : {bilan}"


# ---------------------------------------------------------------- panneau

DOUBLE_CLIC = 0.5  # secondes
_dernier_clic = [0.0]


class ACANIM_OT_enregistrer(bpy.types.Operator, ExportHelper):
    """Double-clic : enregistre l'animation ouverte (avec tes modifications) au format JSON AC-Animations"""
    bl_idname = "acanim.enregistrer"
    bl_label = "Enregistrer le JSON"
    filename_ext = ".json"
    filter_glob: StringProperty(default="*.json", options={"HIDDEN"})

    @classmethod
    def poll(cls, context):
        return armature_ouverte() is not None

    def invoke(self, context, event):
        # Double-clic seulement : Blender n'a pas de double-clic sur un bouton, on compare l'heure des deux clics.
        maintenant = time.monotonic()
        precedent, _dernier_clic[0] = _dernier_clic[0], maintenant
        if maintenant - precedent > DOUBLE_CLIC:
            self.report({"INFO"}, _("Double-clique pour enregistrer"))
            return {"CANCELLED"}
        _dernier_clic[0] = 0.0
        a = armature_ouverte().animation_data.action
        if not self.filepath:
            self.filepath = nom_fichier(a.name, "") + ".json"
        return ExportHelper.invoke(self, context, event)

    def execute(self, context):
        try:
            obj = armature_ouverte()
            anim = importer.exporter(obj, squelette_de(obj))
            with open(self.filepath, "w", encoding="utf-8") as f:
                json.dump(anim, f, ensure_ascii=False, indent=1)
        except Exception as e:  # noqa: BLE001
            self.report({"ERROR"}, _("Erreur : {}", e))
            return {"CANCELLED"}
        msg = _("Enregistré : {}", self.filepath)
        context.scene.acanim_statut = msg
        self.report({"INFO"}, msg)
        return {"FINISHED"}


class ACANIM_OT_jeu(TacheModale, bpy.types.Operator):
    """Ré-encode l'animation ouverte (avec tes modifications) et la pose dans le jeu, qui doit être fermé"""
    bl_idname = "acanim.jeu"
    bl_label = "Envoyer au jeu"
    anim = None

    @classmethod
    def poll(cls, context):
        return ACANIM_OT_enregistrer.poll(context)

    def execute(self, context):
        obj = armature_ouverte()
        if obj.get("acanim_jeu", jeu_actif()) != jeu_actif():
            self.report({"ERROR"}, _("Cette animation vient d'un autre jeu : utilise « Remplacer une autre… » pour la mettre à la place d'une animation de ce jeu"))
            return {"CANCELLED"}
        self.anim = importer.exporter(obj, squelette_de(obj))
        self.message = _("Envoi de {} au jeu…", self.anim["Name"])
        return TacheModale.execute(self, context)

    def travailler(self):
        base = nom_fichier(self.anim["Name"], "")
        rel = "animations/" + base + ".json"
        with open(os.path.join(travail(), rel), "w", encoding="utf-8") as f:
            json.dump(self.anim, f, ensure_ascii=False, indent=1)
        envoyer([rel])
        jeu, trav = jeu_et_travail()
        sortie = moteur("replacer", jeu, trav, base)
        rapatrier_jeu()
        return sortie

    def finir(self, context, sortie):
        return (sortie or "").strip().splitlines()[-1] if sortie else _("Posé dans le jeu")


class ACANIM_OT_retablir(TacheModale, bpy.types.Operator):
    """Remet le jeu comme avant le premier envoi (le jeu doit être fermé)"""
    bl_idname = "acanim.retablir"
    bl_label = "Rétablir le jeu d'origine"

    def invoke(self, context, event):
        return context.window_manager.invoke_confirm(self, event)

    def execute(self, context):
        self.message = _("Rétablissement du jeu…")
        return TacheModale.execute(self, context)

    def travailler(self):
        jeu, trav = jeu_et_travail()
        sortie = moteur("retablir", jeu, trav)
        rapatrier_jeu()
        return sortie

    def finir(self, context, sortie):
        return (sortie or "").strip().splitlines()[-1] if sortie else ""


# ---------------------------------------------------------------- d'un jeu à l'autre : cuisses

POSE_DEBOUT = "xx_h_wait_hipm_footl"   # même nom dans Unity, AC III, Revelations, Brotherhood
# Mirage n'a pas cette pose : sa pose debout est ACE_Nav_Focus_Stand_Idle (comme dans le moteur, transposer.rs).
POSES_DEBOUT = {"mirage": "ACE_Nav_Focus_Stand_Idle"}
CUISSES = ("LeftUpLeg", "RightUpLeg")


def _premieres_rotations(anim):
    r = {}
    for t in anim["Tracks"]:
        k = t.get("Keyframes")
        if k and "LocalRotation" in k[0]:
            r.setdefault(t["TrackID"], k[0]["LocalRotation"])
    return r


def pose_debout(jeu):
    """Rotations de la pose debout d'origine du jeu (gardées dans pose_debout.json du dossier de travail).
    Lue une fois dans le jeu ; refusée si elle a déjà été remplacée par une des nôtres (elle ne serait plus d'origine)."""
    pose = POSES_DEBOUT.get(jeu, POSE_DEBOUT)
    cache = os.path.join(travail_de(jeu), "pose_debout.json")
    if os.path.exists(cache):
        with open(cache, encoding="utf-8") as f:
            return json.load(f)
    try:
        rapatrier(["jeu.json"], jeu)
        with open(os.path.join(travail_de(jeu), "jeu.json"), encoding="utf-8") as f:
            remplacees = json.load(f).get("Remplacees", [])
    except (OSError, ValueError, RuntimeError):
        remplacees = []
    if pose in remplacees:
        raise RuntimeError(_("la pose debout de {} est remplacée : rétablis ce jeu une fois pour lire celle d'origine", jeu))
    dj, trav = jeu_et_travail(jeu)
    moteur("extraire", dj, trav, pose)
    rel = "animations/" + nom_fichier(pose, "") + ".json"
    rapatrier([rel], jeu)
    with open(os.path.join(travail_de(jeu), rel), encoding="utf-8") as f:
        r = _premieres_rotations(json.load(f))
    with open(cache, "w", encoding="utf-8") as f:
        json.dump(r, f)
    return r


def corriger_cuisses(anim, jeu_source, jeu_cible, sq_cible):
    """Les cuisses ne sont pas dans le même repère d'un jeu à l'autre (jusqu'à 166° d'écart entre Unity et
    Brotherhood, comme entre Mirage et Brotherhood). Comme le moteur (transposer.rs) : chaque clé de cuisse
    est tournée par l'écart entre les deux poses debout, q' = (cible · source⁻¹) · q."""
    from mathutils import Quaternion
    ps, pc = pose_debout(jeu_source), pose_debout(jeu_cible)
    ids = {o["Nom"]: o["Id"] for o in sq_cible["Os"]}
    n = 0
    for nom in CUISSES:
        i = ids.get(nom)
        if not i or i not in ps or i not in pc:
            continue
        qs, qc = Quaternion((ps[i][3], *ps[i][:3])), Quaternion((pc[i][3], *pc[i][:3]))
        c = qc @ qs.inverted()
        for t in anim["Tracks"]:
            k = t.get("Keyframes")
            if t["TrackID"] != i or not k or "LocalRotation" not in k[0]:
                continue
            for cle in k:
                v = cle["LocalRotation"]
                q = c @ Quaternion((v[3], *v[:3]))
                cle["LocalRotation"] = [q.x, q.y, q.z, q.w]
            n += 1
    return n


def adapter(source, cible):
    """Met les mouvements de `source` dans le moule de `cible` (JSON AC-Animations/1 tous deux).

    Pistes associées par os et par type (rotation ou position) ; nom, durée, ordre et codecs restent ceux de la cible.
    Clés au-delà de la durée de la cible coupées (pose interpolée à la dernière image) ; pistes sans équivalent gardées.
    """
    import copy
    from mathutils import Quaternion, Vector
    out = copy.deepcopy(cible)
    fin = round(cible["Duration"] * importer.FPS)
    src = {}
    for t in source["Tracks"]:
        if t.get("Keyframes"):
            src[(t["TrackID"], "LocalRotation" in t["Keyframes"][0])] = t["Keyframes"]
    n = 0
    for t in out["Tracks"]:
        if not t.get("Keyframes"):
            continue
        rot = "LocalRotation" in t["Keyframes"][0]
        cles = src.get((t["TrackID"], rot))
        if not cles or (rot and "LocalRotation" not in cles[0]):
            continue
        champ = "LocalRotation" if rot else "LocalPosition"

        def valeur(f):  # valeur de la source à l'image f (interpolée)
            for a, b in zip(cles, cles[1:]):
                if a["Frame"] <= f <= b["Frame"]:
                    x = (f - a["Frame"]) / (b["Frame"] - a["Frame"])
                    if rot:
                        qa = Quaternion((a[champ][3], *a[champ][:3])); qb = Quaternion((b[champ][3], *b[champ][:3]))
                        q = qa.slerp(qb, x); return [q.x, q.y, q.z, q.w]
                    return list(Vector(a[champ]).lerp(Vector(b[champ]), x))
            return (cles[0] if f < cles[0]["Frame"] else cles[-1])[champ]
        images = sorted({min(k["Frame"], fin) for k in cles} | {0})
        if t["codec"] % 3 == 2 and len(t["Keyframes"]) > 1:  # temps en masque : images paires seulement
            images = sorted({2 * round(f / 2) for f in images if 2 * round(f / 2) <= fin})
        elif t["codec"] % 3 == 0 and len(t["Keyframes"]) > 1:  # temps sur 1 octet
            images = [f for f in images if f <= 255]
        if len(t["Keyframes"]) == 1:  # piste à une seule clé : on garde une clé
            images = [0]
        t["Keyframes"] = [{"Frame": f, champ: valeur(f)} for f in images]
        n += 1
    return out, n


class ACANIM_OT_remplacer(TacheModale, bpy.types.Operator):
    """Met l'animation ouverte (avec tes modifications) à la place d'une animation du jeu choisi, jeu fermé.
L'animation peut venir d'un autre jeu (par exemple ouverte dans Unity, mise dans Brotherhood) : les os sont associés par identifiant"""
    bl_idname = "acanim.remplacer"
    bl_label = "Remplacer une autre animation"
    cible: StringProperty(name="Animation cible")
    anim = None
    ident = ""

    @classmethod
    def poll(cls, context):
        return ACANIM_OT_enregistrer.poll(context)

    def invoke(self, context, event):
        return context.window_manager.invoke_props_dialog(self, width=520)

    def draw(self, context):
        obj = armature_ouverte()
        src = obj.get("acanim_jeu", jeu_actif()) if obj else jeu_actif()
        if src != jeu_actif():
            self.layout.label(text=_("De {} vers {}", dict((j[0], j[1]) for j in JEUX).get(src, src),
                                     dict((j[0], j[1]) for j in JEUX)[jeu_actif()]), icon="ARROW_LEFTRIGHT")
        self.layout.label(text=_("Animation à remplacer dans le jeu :"))
        self.layout.prop_search(self, "cible", context.scene, "acanim_liste", text="", icon="VIEWZOOM")

    def execute(self, context):
        e = context.scene.acanim_liste.get(self.cible)
        if e is None:
            self.report({"ERROR"}, _("Choisis une animation de la liste"))
            return {"CANCELLED"}
        self.ident = e.ident
        obj = armature_ouverte()
        self.anim = importer.exporter(obj, squelette_de(obj))
        self.jeu_source = obj.get("acanim_jeu", jeu_actif())
        self.message = _("Envoi de {} à la place de {}…", self.anim["Name"], self.cible)
        return TacheModale.execute(self, context)

    def travailler(self):
        base = nom_fichier(self.cible, self.ident)
        rel = "animations/" + base + ".json"
        chemin = os.path.join(travail(), rel)
        if not os.path.exists(chemin):
            jeu, trav = jeu_et_travail()
            moteur("extraire", jeu, trav, self.ident)
            rapatrier([rel])
        with open(chemin, encoding="utf-8") as f:
            cible = json.load(f)
        if getattr(self, "jeu_source", jeu_actif()) != jeu_actif():
            with open(os.path.join(travail(), "squelette.json"), encoding="utf-8") as f:
                sq = json.load(f)
            corriger_cuisses(self.anim, self.jeu_source, jeu_actif(), sq)
        nouveau, n = adapter(self.anim, cible)
        if not n:
            raise RuntimeError(_("aucun os en commun entre les deux animations"))
        self.pistes = n
        with open(chemin, "w", encoding="utf-8") as f:
            json.dump(nouveau, f, ensure_ascii=False, indent=1)
        envoyer([rel])
        jeu, trav = jeu_et_travail()
        sortie = moteur("replacer", jeu, trav, base)
        rapatrier_jeu()
        return sortie

    def finir(self, context, sortie):
        fin = (sortie or "").strip().splitlines()[-1] if sortie else _("Posé dans le jeu")
        return _("{} pistes reprises", getattr(self, "pistes", 0)) + " — " + fin


# ---------------------------------------------------------------- liste faite depuis un relevé du traceur

# Relevé nommé écrit par le traceur de chaque jeu : une ligne par changement d'animation,
# « temps(ms) lecteur … identifiants » (dernier champ : identifiant(s) en hexadécimal, séparés par des virgules).
RELEVES = {"brotherhood": "trace-lecteurs-acb-noms.txt", "mirage": "trace-animations-mirage.txt"}
_CHOIX_RELEVE = []


class ElementReleve(bpy.types.PropertyGroup):
    nom: StringProperty()
    temps: IntProperty()
    garder: BoolProperty(default=True, description="Garder cette animation dans la liste")


def lire_releve(jeu):
    """Animations du dernier relevé du traceur pour ce jeu, nommées d'après index.tsv : [(temps ms, lecteur, nom)]."""
    p = prefs()
    fichier = RELEVES.get(jeu)
    if not fichier:
        raise RuntimeError(_("Pas de traceur pour ce jeu"))
    local = os.path.join(bpy.path.abspath(p.releves), fichier)
    if p.mode == "LOCAL" or os.path.exists(local):  # Blender sur le PC du jeu : le relevé est là
        chemin = local
    else:
        # Dossier du PC : celui des préférences, sinon ACAnimations à côté du dossier des dossiers de travail.
        dossier = p.pc_releves or _base(p.pc_travail, "\\").replace("\\", "/").rstrip("/").rsplit("/", 1)[0] + "/ACAnimations"
        chemin = os.path.join(travail(), fichier)
        _lancer(["scp", "-q", *_ssh_base(p), _cible(p) + ":" + dossier.replace("\\", "/").rstrip("/") + "/" + fichier, chemin])
    if not os.path.exists(chemin):
        raise RuntimeError(_("Aucun relevé trouvé : {}", chemin))
    noms = {}
    with open(os.path.join(travail(), "index.tsv"), encoding="utf-8", errors="replace") as f:
        next(f, None)
        for l in f:
            c = l.rstrip("\n").split("\t")
            if len(c) >= 3 and c[2]:
                try:
                    noms.setdefault(int(c[1], 16), c[2])
                except ValueError:
                    pass
    ev = []
    with open(chemin, encoding="utf-8", errors="replace") as f:
        for l in f:
            c = l.split()
            if len(c) < 3 or not c[0].isdigit():
                continue
            for i in c[-1].split(","):
                try:
                    n = noms.get(int(i, 16))
                except ValueError:
                    n = None
                if n:
                    ev.append((int(c[0]), c[1], n)); break
    ev.sort(key=lambda e: e[0])
    return ev


HEROS = ("xx_", "ezio_", "altair_", "ack_", "acd_", "ace_", "basim_")
PASSANTS = re.compile(r"(^|_)(npc|npcg|gps|cws|civ|civilian|grd|guard|crowd|cs|cam|3cfacial|facial|ds|phon)(_|$)", re.I)


def du_heros(nom):
    """Animation du héros ou commune (pas celles des passants, des gardes, des cinématiques)."""
    return nom.lower().startswith(HEROS) and not PASSANTS.search(nom)


def remettre_en_ordre(noms):
    """Le jeu joue parfois deux morceaux d'une chaîne sur deux lecteurs : la suite peut alors apparaître avant.
    Les noms disent l'ordre : « …_to_swing_vault_air » vient avant « xx_h_swing_vault_air_… »."""
    def corps(n):
        return re.sub(r"^[a-z]+_[a-z]_", "", n.lower())
    noms = list(noms)
    for _tour in range(len(noms)):
        bouge = False
        for i, x in enumerate(noms):
            m = re.search(r"_to_(.+)$", x.lower())
            if not m:
                continue
            for j in range(i):
                if corps(noms[j]).startswith(m.group(1)) and noms[j] != x:
                    noms.insert(j, noms.pop(i)); bouge = True; break
            if bouge:
                break
        if not bouge:
            break
    return noms


def _choix_releve(self, context):
    return _CHOIX_RELEVE or [("", _("Aucune animation"), "")]


class ACANIM_OT_liste_releve(bpy.types.Operator):
    """Fait une liste personnelle avec les animations du dernier relevé du traceur, de la première à la dernière choisies,
dans l'ordre où le jeu les a jouées (pour « Remplacer une chaîne »). Celles des passants sont écartées ; décoche les autres intruses"""
    bl_idname = "acanim.liste_releve"
    bl_label = "Liste depuis le traceur"
    debut: EnumProperty(name="Première", items=_choix_releve)
    fin: EnumProperty(name="Dernière", items=_choix_releve)
    nom: StringProperty(name="Nom de la liste")

    def _bornes(self):
        a, b = int(self.debut or 0), int(self.fin or 0)
        return (a, b) if a <= b else (b, a)

    def invoke(self, context, event):
        try:
            ev = lire_releve(jeu_actif())
        except Exception as e:  # noqa: BLE001
            self.report({"ERROR"}, str(e)); return {"CANCELLED"}
        el = context.window_manager.acanim_releve
        el.clear(); _CHOIX_RELEVE.clear()
        for t, _l, n in ev:
            if du_heros(n) and n not in el:
                e = el.add(); e.name = e.nom = n; e.temps = t
                _CHOIX_RELEVE.append((str(len(el) - 1), f"{t / 1000:.1f} s   {n}", ""))
        if not len(el):
            self.report({"ERROR"}, _("Aucune animation nommée dans le relevé")); return {"CANCELLED"}
        self.debut, self.fin = _CHOIX_RELEVE[0][0], _CHOIX_RELEVE[-1][0]
        self.nom = _("Chaîne {}", time.strftime("%H:%M"))
        return context.window_manager.invoke_props_dialog(self, width=620)

    def draw(self, context):
        l = self.layout
        l.label(text=_("{} animations du héros dans le relevé", len(_CHOIX_RELEVE)), icon="TIME")
        l.prop(self, "debut")
        l.prop(self, "fin")
        a, b = self._bornes()
        c = l.column(align=True)
        for e in list(context.window_manager.acanim_releve)[a:b + 1]:
            c.prop(e, "garder", text=f"{e.temps / 1000:.1f} s   {e.nom}")
        l.prop(self, "nom")

    def execute(self, context):
        a, b = self._bornes()
        noms = [e.nom for e in list(context.window_manager.acanim_releve)[a:b + 1] if e.garder]
        noms = remettre_en_ordre(noms)
        d = lire_listes(); nom = self.nom.strip() or _("Chaîne")
        d["Listes"][nom] = noms; ecrire_listes(d)
        context.scene.acanim_liste_perso = nom
        context.scene.acanim_statut = _("Liste « {} » : {} animations", nom, len(noms))
        return {"FINISHED"}


# ---------------------------------------------------------------- une animation complète sur une chaîne de morceaux

RACCORD = 6  # images (1/60 s) de fondu vers le jeu au début de la chaîne et à sa fin


def _valeur(cles, champ, f):
    """Valeur des clés `cles` à l'image f (slerp pour une rotation, interpolation linéaire pour une position)."""
    from mathutils import Quaternion, Vector
    for a, b in zip(cles, cles[1:]):
        if a["Frame"] <= f <= b["Frame"]:
            x = (f - a["Frame"]) / ((b["Frame"] - a["Frame"]) or 1)
            if champ == "LocalRotation":
                qa = Quaternion((a[champ][3], *a[champ][:3])); qb = Quaternion((b[champ][3], *b[champ][:3]))
                q = qa.slerp(qb, x); return [q.x, q.y, q.z, q.w]
            return list(Vector(a[champ]).lerp(Vector(b[champ]), x))
    return list((cles[0] if f < cles[0]["Frame"] else cles[-1])[champ])


def troncon(anim, debut, fin, duree, depart_racine):
    """Le passage [debut, fin] (images) de `anim`, ré-échantillonné à chaque image sur `duree` secondes.
    Le déplacement du personnage (piste racine) repart de `depart_racine` : chaque morceau du jeu a le sien."""
    import copy
    out = copy.deepcopy(anim)
    n = max(1, round(duree * importer.FPS))
    out["Duration"] = duree
    for t in out["Tracks"]:
        cles = t.get("Keyframes")
        if not cles:
            continue
        champ = "LocalRotation" if "LocalRotation" in cles[0] else "LocalPosition"
        if len(cles) == 1:
            continue
        nouv = [{"Frame": f, champ: _valeur(cles, champ, debut + (fin - debut) * f / n)} for f in range(n + 1)]
        if t["TrackID"] == importer.RACINE and champ == "LocalPosition" and depart_racine is not None:
            p0 = nouv[0][champ]
            for k in nouv:
                k[champ] = [v - a + b for v, a, b in zip(k[champ], p0, depart_racine)]
        t["Keyframes"] = nouv
    return out


def raccorder(nouveau, origine, au_debut):
    """Fond les premières (ou dernières) images de `nouveau` vers la pose d'origine du jeu, pour l'entrée
    (ou la sortie) de la chaîne : le jeu enchaîne ce qui vient avant ou après sur cette pose."""
    from mathutils import Quaternion, Vector
    fin = round(origine["Duration"] * importer.FPS)
    orig = {(t["TrackID"], "LocalRotation" in t["Keyframes"][0]): t["Keyframes"] for t in origine["Tracks"] if t.get("Keyframes")}
    for t in nouveau["Tracks"]:
        cles = t.get("Keyframes")
        if not cles or len(cles) == 1:
            continue
        rot = "LocalRotation" in cles[0]
        champ = "LocalRotation" if rot else "LocalPosition"
        o = orig.get((t["TrackID"], rot))
        if not o:
            continue
        cible = _valeur(o, champ, 0 if au_debut else fin)
        for k in cles:
            w = 1 - k["Frame"] / RACCORD if au_debut else (k["Frame"] - (fin - RACCORD)) / RACCORD
            if w <= 0:
                continue
            w = min(w, 1.0)
            if rot:
                a = Quaternion((k[champ][3], *k[champ][:3])); b = Quaternion((cible[3], *cible[:3]))
                q = a.slerp(b, w); k[champ] = [q.x, q.y, q.z, q.w]
            else:
                k[champ] = list(Vector(k[champ]).lerp(Vector(cible), w))


class ACANIM_OT_remplacer_chaine(TacheModale, bpy.types.Operator):
    """Découpe l'animation ouverte en morceaux et les met à la place des animations de la liste choisie, dans son ordre
(par exemple la chaîne d'un saut relevée au traceur). Jeu fermé. Coupes : aux marqueurs de la timeline s'il y en a
un de moins que de morceaux, sinon au prorata des durées du jeu"""
    bl_idname = "acanim.remplacer_chaine"
    bl_label = "Remplacer une chaîne"
    raccord: BoolProperty(name="Raccorder au jeu", default=True,
                          description="Fondre le début et la fin vers les poses d'origine du jeu (0,1 s)")
    anim = None

    @classmethod
    def poll(cls, context):
        return ACANIM_OT_enregistrer.poll(context) and _liste_courante(context) is not None

    def _chaine(self, context):
        return lire_listes()["Listes"].get(_liste_courante(context), [])

    def _marqueurs(self, context, n):
        sc = context.scene
        m = sorted(x.frame for x in sc.timeline_markers if sc.frame_start < x.frame < sc.frame_end)
        return m if len(m) == n - 1 else None

    def invoke(self, context, event):
        return context.window_manager.invoke_props_dialog(self, width=520)

    def draw(self, context):
        ch = self._chaine(context)
        l = self.layout
        l.label(text=_("Morceaux remplacés, dans l'ordre de la liste « {} » :", _liste_courante(context)))
        c = l.column(align=True)
        for i, n in enumerate(ch, 1):
            c.label(text=f"{i}. {n}")
        if self._marqueurs(context, len(ch)):
            l.label(text=_("Coupes aux {} marqueurs de la timeline", len(ch) - 1), icon="MARKER_HLT")
        else:
            l.label(text=_("Coupes au prorata des durées du jeu (ou pose {} marqueurs)", max(0, len(ch) - 1)), icon="INFO")
        l.prop(self, "raccord")

    def execute(self, context):
        ch = self._chaine(context)
        if not ch:
            self.report({"ERROR"}, _("La liste est vide")); return {"CANCELLED"}
        if len(set(ch)) != len(ch):
            self.report({"ERROR"}, _("Une animation est deux fois dans la liste")); return {"CANCELLED"}
        self.morceaux = []
        for n in ch:
            e = context.scene.acanim_liste.get(n)
            if e is None or not e.ident:
                self.report({"ERROR"}, _("{} n'est pas une animation de ce jeu", n)); return {"CANCELLED"}
            self.morceaux.append((n, e.ident))
        obj = armature_ouverte()
        self.anim = importer.exporter(obj, squelette_de(obj))
        self.jeu_source = obj.get("acanim_jeu", jeu_actif())
        sc = context.scene
        self.bornes = (sc.frame_start, sc.frame_end)
        self.coupes = self._marqueurs(context, len(ch))
        self.message = _("Envoi de {} en {} morceaux…", self.anim["Name"], len(ch))
        return TacheModale.execute(self, context)

    def travailler(self):
        cibles, rels, bases = [], [], []
        for nom, ident in self.morceaux:
            base = nom_fichier(nom, ident)
            rel = "animations/" + base + ".json"
            if not os.path.exists(os.path.join(travail(), rel)):
                jeu, trav = jeu_et_travail()
                moteur("extraire", jeu, trav, ident)
                rapatrier([rel])
            with open(os.path.join(travail(), rel), encoding="utf-8") as f:
                cibles.append(json.load(f))
            rels.append(rel); bases.append(base)
        if self.jeu_source != jeu_actif():
            with open(os.path.join(travail(), "squelette.json"), encoding="utf-8") as f:
                corriger_cuisses(self.anim, self.jeu_source, jeu_actif(), json.load(f))
        a, b = self.bornes
        durees = [c["Duration"] for c in cibles]
        if self.coupes:
            points = [a, *self.coupes, b]
        else:
            total, cumul, points = sum(durees), 0.0, [a]
            for d in durees:
                cumul += d; points.append(a + (b - a) * cumul / total)
        self.detail = []
        for i, (cible, rel) in enumerate(zip(cibles, rels)):
            racine = next((t["Keyframes"][0]["LocalPosition"] for t in cible["Tracks"]
                           if t["TrackID"] == importer.RACINE and t.get("Keyframes") and "LocalPosition" in t["Keyframes"][0]), None)
            morceau = troncon(self.anim, points[i], points[i + 1], cible["Duration"], racine)
            nouveau, n = adapter(morceau, cible)
            if not n:
                raise RuntimeError(_("aucun os en commun avec {}", cible.get("Name", rel)))
            if self.raccord and i == 0:
                raccorder(nouveau, cible, True)
            if self.raccord and i == len(cibles) - 1:
                raccorder(nouveau, cible, False)
            with open(os.path.join(travail(), rel), "w", encoding="utf-8") as f:
                json.dump(nouveau, f, ensure_ascii=False, indent=1)
            self.detail.append(f"{round(points[i])}-{round(points[i + 1])}")
        envoyer(rels)
        jeu, trav = jeu_et_travail()
        sortie = moteur("replacer", jeu, trav, *bases)
        rapatrier_jeu()
        return sortie

    def finir(self, context, sortie):
        fin = (sortie or "").strip().splitlines()[-1] if sortie else _("Posé dans le jeu")
        return _("{} morceaux (images {})", len(self.detail), ", ".join(self.detail)) + " — " + fin


class ACANIM_OT_vider(TacheModale, bpy.types.Operator):
    """Retire toutes tes animations du jeu (vide DataPC_extra_patch_02.forge ; le jeu doit être fermé)"""
    bl_idname = "acanim.vider"
    bl_label = "Vider le patch_02"

    def invoke(self, context, event):
        return context.window_manager.invoke_confirm(self, event)

    def execute(self, context):
        self.message = _("Vidage du patch_02…")
        return TacheModale.execute(self, context)

    def travailler(self):
        jeu, trav = jeu_et_travail()
        sortie = moteur("vider", jeu, trav)
        rapatrier_jeu()
        return sortie

    def finir(self, context, sortie):
        return (sortie or "").strip().splitlines()[-1] if sortie else ""


# ---------------------------------------------------------------- opérateurs des listes personnelles

def _liste_courante(context):
    n = context.scene.acanim_liste_perso
    return None if n in ("", "TOUT") else n


class ACANIM_OT_liste_nouvelle(bpy.types.Operator):
    """Crée une liste personnelle"""
    bl_idname = "acanim.liste_nouvelle"
    bl_label = "Nouvelle liste"
    nom: StringProperty(name="Nom")

    def invoke(self, context, event):
        self.nom = _("Ma liste")
        return context.window_manager.invoke_props_dialog(self)

    def execute(self, context):
        d = lire_listes(); nom = self.nom.strip()
        if not nom or nom in d["Listes"]:
            self.report({"ERROR"}, _("Nom vide ou déjà pris")); return {"CANCELLED"}
        d["Listes"][nom] = []; ecrire_listes(d)
        context.scene.acanim_liste_perso = nom
        return {"FINISHED"}


class ACANIM_OT_liste_renommer(bpy.types.Operator):
    """Renomme la liste choisie"""
    bl_idname = "acanim.liste_renommer"
    bl_label = "Renommer la liste"
    nom: StringProperty(name="Nom")

    @classmethod
    def poll(cls, context):
        return _liste_courante(context) is not None

    def invoke(self, context, event):
        self.nom = _liste_courante(context)
        return context.window_manager.invoke_props_dialog(self)

    def execute(self, context):
        d = lire_listes(); ancien = _liste_courante(context); nom = self.nom.strip()
        if not nom or (nom != ancien and nom in d["Listes"]):
            self.report({"ERROR"}, _("Nom vide ou déjà pris")); return {"CANCELLED"}
        d["Listes"][nom] = d["Listes"].pop(ancien); ecrire_listes(d)
        context.scene.acanim_liste_perso = nom
        return {"FINISHED"}


class ACANIM_OT_liste_supprimer(bpy.types.Operator):
    """Supprime la liste choisie (les animations et les JSON importés restent)"""
    bl_idname = "acanim.liste_supprimer"
    bl_label = "Supprimer la liste"

    @classmethod
    def poll(cls, context):
        return _liste_courante(context) is not None

    def invoke(self, context, event):
        return context.window_manager.invoke_confirm(self, event)

    def execute(self, context):
        d = lire_listes(); d["Listes"].pop(_liste_courante(context), None); ecrire_listes(d)
        context.scene.acanim_liste_perso = "TOUT"
        return {"FINISHED"}


class ACANIM_OT_liste_ajouter(bpy.types.Operator):
    """Ajoute l'animation ouverte à la liste choisie, ou l'en retire si elle y est déjà"""
    bl_idname = "acanim.liste_ajouter"
    bl_label = "Ajouter / retirer l'animation ouverte"

    @classmethod
    def poll(cls, context):
        return _liste_courante(context) is not None and armature_ouverte() is not None

    def execute(self, context):
        nom = armature_ouverte().animation_data.action.name
        d = lire_listes(); l = d["Listes"][_liste_courante(context)]
        if nom in l:
            l.remove(nom); msg = _("{} retirée de la liste", nom)
        else:
            l.append(nom); msg = _("{} ajoutée à la liste", nom)
        ecrire_listes(d)
        context.scene.acanim_statut = msg
        return {"FINISHED"}


def vers_ac_animations(a):
    """Rend un JSON AC-Animations/1 ; accepte aussi le format de Puppet Native (Name, Length, Tracks),
    celui des convertisseurs d'autres jeux (rna_/sb_psa_to_ac_puppet.py) : mêmes pistes, mêmes unités de temps."""
    if a.get("Format") == "AC-Animations/1" and "Tracks" in a:
        return a
    if "Length" in a and isinstance(a.get("Tracks"), list):
        pistes = []
        for i, t in enumerate(a["Tracks"]):
            t = dict(t); t.pop("infotype", None)
            pistes.append({"TrackIndex": i, "TrackID": str(t.get("TrackID")), **{k: v for k, v in t.items() if k != "TrackID"}})
        return reference_relative({"Format": "AC-Animations/1", "Name": a.get("Name", ""), "Duration": float(a["Length"]),
                                   "Source": "Puppet Native", "Tracks": pistes})
    raise ValueError(_("format non reconnu"))


REFERENCE = "743623600"  # os Reference (bassin) ; la piste « 0 » porte le déplacement du personnage


def reference_relative(a):
    """Dans Mirage, le déplacement du personnage est sur la piste « 0 » et Reference reste près de l'origine.
    Certains convertisseurs (Rooftops & Alleys) mettent aussi le déplacement sur Reference : le jeu l'applique
    alors deux fois et le personnage s'envole. Si Reference suit la piste « 0 », on la rend relative à celle-ci."""
    from mathutils import Vector
    pos = lambda tid: next((t for t in a["Tracks"] if t.get("TrackID") == tid and t.get("Keyframes")
                            and "LocalPosition" in t["Keyframes"][0]), None)
    racine, ref = pos("0"), pos(REFERENCE)
    if not racine or not ref:
        return a
    cr = racine["Keyframes"]

    def r(f):
        for x, y in zip(cr, cr[1:]):
            if x["Frame"] <= f <= y["Frame"]:
                return Vector(x["LocalPosition"]).lerp(Vector(y["LocalPosition"]), (f - x["Frame"]) / (y["Frame"] - x["Frame"]))
        return Vector((cr[0] if f < cr[0]["Frame"] else cr[-1])["LocalPosition"])
    course = max((r(k["Frame"]).xy.length for k in ref["Keyframes"]), default=0)
    reste = max((Vector(k["LocalPosition"]).xy - r(k["Frame"]).xy).length for k in ref["Keyframes"])
    if course > 0.5 and reste < course / 3:  # Reference suit la racine : déplacement en double
        for k in ref["Keyframes"]:
            v = Vector(k["LocalPosition"]) - r(k["Frame"])
            k["LocalPosition"] = [v.x, v.y, v.z]
    return a


class ACANIM_OT_liste_importer(bpy.types.Operator, ImportHelper):
    """Importe des fichiers JSON (AC-Animations ou Puppet Native) dans la liste choisie (ils s'ouvrent ensuite comme les autres)"""
    bl_idname = "acanim.liste_importer"
    bl_label = "Importer des JSON"
    filename_ext = ".json"
    filter_glob: StringProperty(default="*.json", options={"HIDDEN"})
    files: CollectionProperty(type=bpy.types.OperatorFileListElement, options={"HIDDEN", "SKIP_SAVE"})
    directory: StringProperty(subtype="DIR_PATH", options={"HIDDEN"})

    @classmethod
    def poll(cls, context):
        return _liste_courante(context) is not None

    def execute(self, context):
        d = lire_listes(); cible = d["Listes"][_liste_courante(context)]
        noms = [f.name for f in self.files if f.name] or [os.path.basename(self.filepath)]
        os.makedirs(os.path.join(travail(), "importees"), exist_ok=True)
        ok, refus = 0, []
        for n in noms:
            chemin = os.path.join(self.directory or os.path.dirname(self.filepath), n)
            try:
                with open(chemin, encoding="utf-8") as f:
                    a = json.load(f)
                a = vers_ac_animations(a)
            except Exception as e:  # noqa: BLE001
                refus.append(f"{n} ({e})"); continue
            nom = os.path.splitext(n)[0]
            rel = "importees/" + nom_fichier(nom, "") + ".json"
            with open(os.path.join(travail(), rel), "w", encoding="utf-8") as f:
                json.dump(a, f, ensure_ascii=False, indent=1)
            d["Importees"][nom] = rel
            if nom not in cible:
                cible.append(nom)
            ok += 1
        ecrire_listes(d)
        charger_index(context.scene)
        msg = _("{} JSON importés", ok) + (" — " + _("refusés : {}", ", ".join(refus)) if refus else "")
        context.scene.acanim_statut = msg
        self.report({"WARNING"} if refus else {"INFO"}, msg)
        return {"FINISHED"}


# ---------------------------------------------------------------- bibliothèque hors jeu (bibliotheque/)
# Des listes qui ne dépendent d'aucun jeu : on y met l'animation ouverte (avec ses modifications), avec le
# squelette de son jeu, puis on la rouvre plus tard pour la remettre dans n'importe quel jeu (« Remplacer une autre… »).

def _biblio():
    return os.path.join(_base(os.path.expanduser(prefs().travail), os.sep), "bibliotheque")


def lire_biblio():
    try:
        with open(os.path.join(_biblio(), "bibliotheque.json"), encoding="utf-8") as f:
            d = json.load(f)
    except (OSError, ValueError):
        d = {}
    d.setdefault("Listes", {})
    return d


def ecrire_biblio(d):
    os.makedirs(_biblio(), exist_ok=True)
    with open(os.path.join(_biblio(), "bibliotheque.json"), "w", encoding="utf-8") as f:
        json.dump(d, f, ensure_ascii=False, indent=1)


def _choix_biblio(self, context):
    _AFFICHES["biblio"] = [(n, n, "") for n in sorted(lire_biblio()["Listes"])] or [("", _("Aucune liste"), "")]
    return _AFFICHES["biblio"]


class ACANIM_OT_biblio_ajouter(bpy.types.Operator):
    """Met l'animation ouverte (avec tes modifications) dans une liste de la bibliothèque, hors de tout jeu"""
    bl_idname = "acanim.biblio_ajouter"
    bl_label = "Mettre dans la bibliothèque"
    liste: StringProperty(name="Liste")

    @classmethod
    def poll(cls, context):
        return armature_ouverte() is not None

    def invoke(self, context, event):
        self.liste = context.scene.acanim_biblio or _("Ma bibliothèque")
        return context.window_manager.invoke_props_dialog(self, width=420)

    def draw(self, context):
        self.layout.label(text=_("Liste (existante ou nouvelle) :"))
        self.layout.prop(self, "liste", text="")

    def execute(self, context):
        liste = self.liste.strip()
        if not liste:
            self.report({"ERROR"}, _("Donne un nom de liste"))
            return {"CANCELLED"}
        try:
            obj = armature_ouverte()
            jeu = obj.get("acanim_jeu", jeu_actif())
            anim = importer.exporter(obj, squelette_de(obj))
            nom = anim.get("Name") or obj.animation_data.action.name
            os.makedirs(os.path.join(_biblio(), "animations"), exist_ok=True)
            rel = "animations/" + jeu + "_" + nom_fichier(nom, "") + ".json"
            with open(os.path.join(_biblio(), rel), "w", encoding="utf-8") as f:
                json.dump(anim, f, ensure_ascii=False, indent=1)
            sq = "squelette-" + jeu + ".json"
            with open(os.path.join(_biblio(), sq), "w", encoding="utf-8") as f:
                json.dump(squelette_de(obj), f, ensure_ascii=False)
        except Exception as e:  # noqa: BLE001
            self.report({"ERROR"}, _("Erreur : {}", e))
            return {"CANCELLED"}
        d = lire_biblio(); l = d["Listes"].setdefault(liste, [])
        l[:] = [x for x in l if x["Fichier"] != rel] + [{"Nom": nom, "Jeu": jeu, "Fichier": rel, "Squelette": sq}]
        ecrire_biblio(d)
        context.scene.acanim_biblio = liste
        msg = _("{} mise dans la bibliothèque ({})", nom, liste)
        context.scene.acanim_statut = msg
        self.report({"INFO"}, msg)
        return {"FINISHED"}


class ACANIM_OT_biblio_ouvrir(bpy.types.Operator):
    """Ouvre cette animation de la bibliothèque sur le personnage de son jeu ; « Remplacer une autre… » la met ensuite dans le jeu choisi"""
    bl_idname = "acanim.biblio_ouvrir"
    bl_label = "Ouvrir depuis la bibliothèque"
    fichier: StringProperty()

    def execute(self, context):
        e = next((x for l in lire_biblio()["Listes"].values() for x in l if x["Fichier"] == self.fichier), None)
        if e is None:
            return {"CANCELLED"}
        try:
            with open(os.path.join(_biblio(), e["Fichier"]), encoding="utf-8") as f:
                anim = json.load(f)
            with open(os.path.join(_biblio(), e["Squelette"]), encoding="utf-8") as f:
                sq = json.load(f)
            os.makedirs(travail_de(e["Jeu"]), exist_ok=True)
            if not os.path.exists(os.path.join(travail_de(e["Jeu"]), "squelette.json")):
                with open(os.path.join(travail_de(e["Jeu"]), "squelette.json"), "w", encoding="utf-8") as f:
                    json.dump(sq, f, ensure_ascii=False)
            armature = profil_de(e["Jeu"]).ARMATURE
            bilan = importer.ouvrir(context, sq, anim, armature)
            obj = bpy.data.objects.get(armature)
            if obj:
                obj["acanim_jeu"] = e["Jeu"]
                context.view_layer.objects.active = obj
        except Exception as ex:  # noqa: BLE001
            self.report({"ERROR"}, _("Erreur : {}", ex))
            return {"CANCELLED"}
        msg = f"{e['Nom']} : {bilan}"
        context.scene.acanim_statut = msg
        self.report({"INFO"}, msg)
        return {"FINISHED"}


class ACANIM_OT_biblio_retirer(bpy.types.Operator):
    """Retire cette animation de la liste de la bibliothèque"""
    bl_idname = "acanim.biblio_retirer"
    bl_label = "Retirer de la bibliothèque"
    fichier: StringProperty()

    def execute(self, context):
        d = lire_biblio(); n = context.scene.acanim_biblio
        if n in d["Listes"]:
            d["Listes"][n] = [x for x in d["Listes"][n] if x["Fichier"] != self.fichier]
            if not d["Listes"][n]:
                del d["Listes"][n]
            ecrire_biblio(d)
        return {"FINISHED"}


class ACANIM_PT_panneau(bpy.types.Panel):
    bl_label = "AC Animations"
    bl_space_type = "VIEW_3D"
    bl_region_type = "UI"
    bl_category = "AC Animations"

    def draw(self, context):
        l = self.layout
        s = context.scene
        l.prop(s, "acanim_jeu", text=_("Jeu"))
        obj = armature_ouverte()
        if obj and obj.get("acanim_jeu", s.acanim_jeu) != s.acanim_jeu:
            l.label(text=_("Ouverte : {} ({})", obj.animation_data.action.name, obj.name), icon="ARMATURE_DATA")
        l.operator("acanim.liste", text=_("Récupérer la liste des animations"), icon="FILE_REFRESH")
        if s.acanim_statut:
            l.label(text=s.acanim_statut, icon="INFO")
        if len(s.acanim_liste):
            l.operator("acanim.enregistrer", text=_("Enregistrer le JSON…"), icon="FILE_TICK")
            r = l.row(align=True)
            r.operator("acanim.jeu", text=_("Envoyer au jeu"), icon="EXPORT")
            r.operator("acanim.retablir", text=_("Rétablir le jeu"), icon="LOOP_BACK")
            r = l.row(align=True)
            r.operator("acanim.remplacer", text=_("Remplacer une autre…"), icon="ARROW_LEFTRIGHT")
            r.operator("acanim.vider", text=_("Vider le patch_02"), icon="TRASH")
            if s.acanim_liste_perso not in ("", "TOUT"):
                l.operator("acanim.remplacer_chaine", text=_("Remplacer une chaîne (liste « {} »)…", s.acanim_liste_perso), icon="LINKED")
        b = l.box()
        b.label(text=_("Bibliothèque (hors jeu)"), icon="ASSET_MANAGER")
        b.operator("acanim.biblio_ajouter", text=_("Mettre l'ouverte dans la bibliothèque…"), icon="ADD")
        d = lire_biblio()["Listes"]
        if d:
            b.prop(s, "acanim_biblio", text="", icon="BOOKMARKS")
            noms = dict((j[0], j[1]) for j in JEUX)
            for e in d.get(s.acanim_biblio, []):
                r = b.row(align=True)
                op = r.operator("acanim.biblio_ouvrir", text=f"{e['Nom']}  ({noms.get(e['Jeu'], e['Jeu'])})", icon="ACTION")
                op.fichier = e["Fichier"]
                r.operator("acanim.biblio_retirer", text="", icon="X").fichier = e["Fichier"]
            b.label(text=_("Ouvre-la, choisis le jeu, puis « Remplacer une autre… »"), icon="INFO")
        if len(s.acanim_liste):
            l.prop(s, "acanim_filtre", text="", icon="VIEWZOOM")
            r = l.row(align=True)
            r.prop(s, "acanim_liste_perso", text="", icon="BOOKMARKS")
            r.operator("acanim.liste_nouvelle", text="", icon="ADD")
            r.operator("acanim.liste_renommer", text="", icon="GREASEPENCIL")
            r.operator("acanim.liste_supprimer", text="", icon="X")
            if s.acanim_jeu in RELEVES:
                l.operator("acanim.liste_releve", text=_("Liste depuis le traceur…"), icon="REC")
            if s.acanim_liste_perso not in ("", "TOUT"):
                r = l.row(align=True)
                r.operator("acanim.liste_ajouter", text=_("Ajouter / retirer l'ouverte"), icon="BOOKMARKS")
                r.operator("acanim.liste_importer", text=_("Importer des JSON…"), icon="IMPORT")
            l.prop(s, "acanim_categorie", text="")
            l.prop(s, "acanim_entite", text="")
            l.prop(s, "acanim_seulement_decodables", text=_("Seulement celles qui s'ouvrent"))
            l.template_list("ACANIM_UL_liste", "", s, "acanim_liste", s, "acanim_index",
                            rows=18)


classes = (Preferences, Ligne, ElementReleve, ACANIM_UL_liste, ACANIM_OT_liste, ACANIM_OT_ouvrir, ACANIM_OT_enregistrer, ACANIM_OT_jeu, ACANIM_OT_retablir, ACANIM_OT_remplacer, ACANIM_OT_remplacer_chaine, ACANIM_OT_liste_releve, ACANIM_OT_vider, ACANIM_OT_liste_nouvelle, ACANIM_OT_liste_renommer, ACANIM_OT_liste_supprimer, ACANIM_OT_liste_ajouter, ACANIM_OT_liste_importer, ACANIM_OT_biblio_ajouter, ACANIM_OT_biblio_ouvrir, ACANIM_OT_biblio_retirer, ACANIM_PT_panneau)


def _jeu_change(self, context):
    """Autre jeu choisi : sa liste (si elle a déjà été récupérée), sinon une liste vide."""
    context.scene.acanim_liste.clear()
    for cle in ("entite", "categorie"):
        _CHOIX[cle] = _CHOIX[cle][:1]
    try:
        if os.path.exists(os.path.join(travail(), "index.tsv")):
            n, ok = charger_index(context.scene)
            context.scene.acanim_statut = _("{} animations, dont {} qui s'ouvrent", n, ok)
        else:
            context.scene.acanim_statut = _("Clique sur « Récupérer la liste des animations »")
    except Exception as e:  # noqa: BLE001
        context.scene.acanim_statut = _("Erreur : {}", str(e)[:200])


@bpy.app.handlers.persistent
def _au_chargement(_):
    try:
        if not len(bpy.context.scene.acanim_liste) and os.path.exists(os.path.join(travail(), "index.tsv")):
            charger_index(bpy.context.scene)
    except Exception:  # noqa: BLE001
        pass


def register():
    for c in classes:
        bpy.utils.register_class(c)
    bpy.types.Scene.acanim_liste = CollectionProperty(type=Ligne)
    bpy.types.Scene.acanim_index = IntProperty()
    bpy.types.Scene.acanim_statut = StringProperty()
    bpy.types.Scene.acanim_filtre = StringProperty(name="Chercher", description="Un ou plusieurs mots du nom de l'animation",
                                                   options={"TEXTEDIT_UPDATE"})
    bpy.types.Scene.acanim_seulement_decodables = BoolProperty(
        name="Seulement celles qui s'ouvrent", default=True,
        description="Cacher les animations que le moteur ne sait pas encore décoder")
    bpy.types.Scene.acanim_entite = EnumProperty(name="Entité", items=_choix("entite"))
    bpy.types.Scene.acanim_categorie = EnumProperty(name="Catégorie", items=_choix("categorie"))
    bpy.types.Scene.acanim_liste_perso = EnumProperty(name="Liste", items=_choix_listes)
    bpy.types.Scene.acanim_biblio = EnumProperty(name="Bibliothèque", items=_choix_biblio)
    bpy.types.WindowManager.acanim_releve = CollectionProperty(type=ElementReleve)
    bpy.types.Scene.acanim_jeu = EnumProperty(name="Jeu", items=JEUX, default="mirage", update=_jeu_change,
                                              description="Jeu dont on voit la liste ; l'animation ouverte reste dans la scène quand on change de jeu")
    bpy.app.handlers.load_post.append(_au_chargement)


def unregister():
    if _au_chargement in bpy.app.handlers.load_post:
        bpy.app.handlers.load_post.remove(_au_chargement)
    for a in ("acanim_jeu", "acanim_liste", "acanim_index", "acanim_statut", "acanim_seulement_decodables", "acanim_filtre", "acanim_entite", "acanim_categorie", "acanim_liste_perso", "acanim_biblio"):
        delattr(bpy.types.Scene, a)
    del bpy.types.WindowManager.acanim_releve
    for c in reversed(classes):
        bpy.utils.unregister_class(c)
