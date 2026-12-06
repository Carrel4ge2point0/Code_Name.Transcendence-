"""AC Animations — add-on Blender (J1 : liste des animations, ouverture sur le squelette).

L'add-on ne touche jamais au jeu : il lit le dossier de travail (index.tsv, squelette.json,
animations/*.json) et appelle le moteur `acanim`, en local ou sur un PC par SSH.
"""
bl_info = {
    "name": "AC Animations",
    "author": "AC Animations",
    "version": (0, 1, 0),
    "blender": (4, 2, 0),
    "location": "Vue 3D > barre latérale (N) > AC Animations",
    "description": "Ouvrir les animations d'Assassin's Creed Mirage dans Blender",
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

def nom_armature():
    """Nom de l'armature du jeu du dossier de travail (Basim pour Mirage), d'après squelette.json."""
    try:
        with open(os.path.join(travail(), "squelette.json"), encoding="utf-8") as f:
            return jeux.profil(json.load(f)).ARMATURE
    except (OSError, ValueError):
        return jeux.mirage.ARMATURE


# ---------------------------------------------------------------- réglages

class Preferences(bpy.types.AddonPreferences):
    bl_idname = __package__

    langue: EnumProperty(name="Langue", items=LANGUES, default="AUTO")
    mode: EnumProperty(name="Moteur", items=[
        ("SSH", "Sur un PC (SSH)", "Le moteur et le jeu sont sur un PC Windows ; le dossier de travail est copié ici"),
        ("LOCAL", "Sur cette machine", "Le moteur et le jeu sont sur cette machine"),
    ], default="SSH")
    travail: StringProperty(name="Dossier de travail (ici)", subtype="DIR_PATH",
                            default=os.path.join(os.path.expanduser("~"), "Documents", "ACAnimations", "travail"))
    acanim: StringProperty(name="Dossier des modules", subtype="DIR_PATH", default="",
                           description="Dossier qui contient acanim-extraire et acanim-replacer")
    jeu: StringProperty(name="Dossier du jeu", subtype="DIR_PATH",
                        default=r"C:\Program Files (x86)\Ubisoft\Ubisoft Game Launcher\games\Assassin's Creed Mirage")
    hote: StringProperty(name="PC (adresse)", default="")
    utilisateur: StringProperty(name="Utilisateur SSH", default="")
    cle: StringProperty(name="Clé SSH", subtype="FILE_PATH", default="")
    alias_cle: StringProperty(name="Alias de clé d'hôte (facultatif)", default="")
    pc_travail: StringProperty(name="Dossier de travail (PC)", default=r"C:\ACAnimations\travail")
    pc_acanim: StringProperty(name="Dossier des modules (PC)",
                              default=r"C:\ACAnimations\modules")

    def draw(self, context):
        l = self.layout
        l.prop(self, "langue", text=_("Langue"))
        l.prop(self, "mode", text=_("Moteur"))
        props = ["travail"] + (["acanim", "jeu"] if self.mode == "LOCAL"
                               else ["hote", "utilisateur", "cle", "alias_cle", "pc_travail", "pc_acanim", "jeu"])
        for p in props:
            l.prop(self, p, text=_(self.bl_rna.properties[p].name))


def prefs():
    return bpy.context.preferences.addons[__package__].preferences


def travail():
    return os.path.expanduser(prefs().travail)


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


def moteur(*args):
    """Lance le module qui fait cette commande : acanim-replacer (replacer, vider, retablir) ou acanim-extraire."""
    p = prefs()
    prog = "acanim-replacer" if args[0] in ("replacer", "vider", "retablir") else "acanim-extraire"
    if p.mode == "LOCAL":
        dossier = bpy.path.abspath(p.acanim)
        if dossier.lower().endswith((".exe", "acanim")):  # ancien réglage : chemin du programme
            dossier = os.path.dirname(dossier)
        exe = os.path.join(dossier, prog + (".exe" if os.name == "nt" else ""))
        return _lancer([exe, *args])
    q = lambda s: '"' + s + '"'
    dossier = p.pc_acanim.rstrip("\\/")
    if dossier.lower().endswith(".exe"):
        dossier = dossier.rsplit("\\", 1)[0]
    distante = " ".join([q(dossier + "\\" + prog + ".exe")] + [q(a) for a in args])
    return _lancer(["ssh", *_ssh_base(p), _cible(p), distante])


def jeu_et_travail():
    p = prefs()
    return (p.jeu, travail() if p.mode == "LOCAL" else p.pc_travail)


def rapatrier(relatifs):
    """Copie des fichiers du dossier de travail du PC vers celui d'ici (mode SSH)."""
    p = prefs()
    if p.mode == "LOCAL":
        return
    for rel in relatifs:
        dest = os.path.join(travail(), rel)
        os.makedirs(os.path.dirname(dest), exist_ok=True)
        source = p.pc_travail.replace("\\", "/") + "/" + rel
        _lancer(["scp", "-q", *_ssh_base(p), _cible(p) + ":" + source, dest])


def envoyer(relatifs):
    """Copie des fichiers du dossier de travail d'ici vers celui du PC (mode SSH)."""
    p = prefs()
    if p.mode == "LOCAL":
        return
    for rel in relatifs:
        cible = p.pc_travail.replace("\\", "/") + "/" + rel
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
            rapatrier(["index.tsv", "squelette.json"])
            rapatrier_jeu()
            try:
                rapatrier(["mesure.tsv"])
            except RuntimeError:
                pass

    def finir(self, context, _):
        n, ok = charger_index(context.scene)
        return _("{} animations, dont {} qui s'ouvrent", n, ok)


class ACANIM_OT_ouvrir(TacheModale, bpy.types.Operator):
    """Extrait cette animation si besoin et l'ouvre sur le squelette de Basim"""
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
        obj = bpy.data.objects.get(nom_armature())
        a = obj.animation_data.action if obj and obj.animation_data else None
        return a is not None and "acanim_json" in a

    def invoke(self, context, event):
        # Double-clic seulement : Blender n'a pas de double-clic sur un bouton, on compare l'heure des deux clics.
        maintenant = time.monotonic()
        precedent, _dernier_clic[0] = _dernier_clic[0], maintenant
        if maintenant - precedent > DOUBLE_CLIC:
            self.report({"INFO"}, _("Double-clique pour enregistrer"))
            return {"CANCELLED"}
        _dernier_clic[0] = 0.0
        a = bpy.data.objects[nom_armature()].animation_data.action
        if not self.filepath:
            self.filepath = nom_fichier(a.name, "") + ".json"
        return ExportHelper.invoke(self, context, event)

    def execute(self, context):
        try:
            with open(os.path.join(travail(), "squelette.json"), encoding="utf-8") as f:
                sq = json.load(f)
            anim = importer.exporter(bpy.data.objects[nom_armature()], sq)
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
        with open(os.path.join(travail(), "squelette.json"), encoding="utf-8") as f:
            sq = json.load(f)
        self.anim = importer.exporter(bpy.data.objects[nom_armature()], sq)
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
    """Met l'animation ouverte (avec tes modifications) à la place d'une autre animation du jeu (jeu fermé)"""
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
        self.layout.label(text=_("Animation à remplacer dans le jeu :"))
        self.layout.prop_search(self, "cible", context.scene, "acanim_liste", text="", icon="VIEWZOOM")

    def execute(self, context):
        e = context.scene.acanim_liste.get(self.cible)
        if e is None:
            self.report({"ERROR"}, _("Choisis une animation de la liste"))
            return {"CANCELLED"}
        self.ident = e.ident
        with open(os.path.join(travail(), "squelette.json"), encoding="utf-8") as f:
            sq = json.load(f)
        self.anim = importer.exporter(bpy.data.objects[nom_armature()], sq)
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
        nouveau, n = adapter(self.anim, cible)
        if not n:
            raise RuntimeError(_("aucun os en commun entre les deux animations"))
        with open(chemin, "w", encoding="utf-8") as f:
            json.dump(nouveau, f, ensure_ascii=False, indent=1)
        envoyer([rel])
        jeu, trav = jeu_et_travail()
        sortie = moteur("replacer", jeu, trav, base)
        rapatrier_jeu()
        return sortie

    def finir(self, context, sortie):
        return (sortie or "").strip().splitlines()[-1] if sortie else _("Posé dans le jeu")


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
        o = bpy.data.objects.get(nom_armature())
        return _liste_courante(context) is not None and o and o.animation_data and o.animation_data.action

    def execute(self, context):
        nom = bpy.data.objects[nom_armature()].animation_data.action.name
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


class ACANIM_PT_panneau(bpy.types.Panel):
    bl_label = "AC Animations"
    bl_space_type = "VIEW_3D"
    bl_region_type = "UI"
    bl_category = "AC Animations"

    def draw(self, context):
        l = self.layout
        s = context.scene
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
            l.prop(s, "acanim_filtre", text="", icon="VIEWZOOM")
            r = l.row(align=True)
            r.prop(s, "acanim_liste_perso", text="", icon="BOOKMARKS")
            r.operator("acanim.liste_nouvelle", text="", icon="ADD")
            r.operator("acanim.liste_renommer", text="", icon="GREASEPENCIL")
            r.operator("acanim.liste_supprimer", text="", icon="X")
            if s.acanim_liste_perso not in ("", "TOUT"):
                r = l.row(align=True)
                r.operator("acanim.liste_ajouter", text=_("Ajouter / retirer l'ouverte"), icon="BOOKMARKS")
                r.operator("acanim.liste_importer", text=_("Importer des JSON…"), icon="IMPORT")
            l.prop(s, "acanim_categorie", text="")
            l.prop(s, "acanim_entite", text="")
            l.prop(s, "acanim_seulement_decodables", text=_("Seulement celles qui s'ouvrent"))
            l.template_list("ACANIM_UL_liste", "", s, "acanim_liste", s, "acanim_index",
                            rows=18)


classes = (Preferences, Ligne, ACANIM_UL_liste, ACANIM_OT_liste, ACANIM_OT_ouvrir, ACANIM_OT_enregistrer, ACANIM_OT_jeu, ACANIM_OT_retablir, ACANIM_OT_remplacer, ACANIM_OT_vider, ACANIM_OT_liste_nouvelle, ACANIM_OT_liste_renommer, ACANIM_OT_liste_supprimer, ACANIM_OT_liste_ajouter, ACANIM_OT_liste_importer, ACANIM_PT_panneau)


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
    bpy.app.handlers.load_post.append(_au_chargement)


def unregister():
    if _au_chargement in bpy.app.handlers.load_post:
        bpy.app.handlers.load_post.remove(_au_chargement)
    for a in ("acanim_liste", "acanim_index", "acanim_statut", "acanim_seulement_decodables", "acanim_filtre", "acanim_entite", "acanim_categorie", "acanim_liste_perso"):
        delattr(bpy.types.Scene, a)
    for c in reversed(classes):
        bpy.utils.unregister_class(c)
