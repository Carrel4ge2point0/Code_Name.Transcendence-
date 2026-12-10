"""Construit l'armature du personnage depuis squelette.json et pose une animation AC-Animations/1 dessus.

Repère : l'os Blender a son axe Y le long de l'axe X local de l'os du jeu (C ci-dessous).
Pour un os de pose de repos locale L_r et de pose animée L_a (repère du parent, côté jeu),
la pose Blender vaut  C⁻¹ · L_r⁻¹ · L_a · C  : rotation C⁻¹ R_r⁻¹ R_a C, translation C⁻¹ R_r⁻¹ (T_a − T_r).
"""
import json
import bpy

from .traductions import _
from . import jeux
from mathutils import Matrix, Quaternion, Vector

FPS = 60          # unités de temps du fichier
FPS_LECTURE = 30  # vitesse de lecture dans Blender, comme les outils web
C = Matrix(((0, 1, 0), (-1, 0, 0), (0, 0, 1)))  # colonnes : os X = −Y jeu, os Y = X jeu, os Z = Z jeu
C_INV = C.transposed()
LONGUEUR_MIN = 0.03
LONGUEUR_MAX = 0.6     # au-delà, l'enfant est un os auxiliaire, pas le prolongement de l'os
LONGUEUR_DEFAUT = 0.12
RACINE = "0"  # piste du déplacement du personnage (root motion), sans os dans le squelette


def q_jeu(v):
    """Quaternion du jeu (x, y, z, w) -> mathutils."""
    return Quaternion((v[3], v[0], v[1], v[2])).normalized()


# ---------------------------------------------------------------- armature

def armature(context, sq, nom):
    obj = bpy.data.objects.get(nom)
    if obj and obj.type == "ARMATURE" and obj.get("acanim_squelette") == sq.get("Nom"):
        return obj
    os_ = sq["Os"]
    globales = []
    for o in os_:
        loc = Matrix.Translation(Vector(o["LocalPosition"])) @ q_jeu(o["LocalRotation"]).to_matrix().to_4x4()
        globales.append(loc if o["Parent"] is None else globales[o["Parent"]] @ loc)
    donnees = bpy.data.armatures.new(nom)
    obj = bpy.data.objects.new(nom, donnees)
    context.scene.collection.objects.link(obj)
    obj["acanim_squelette"] = sq.get("Nom")
    donnees.display_type = "STICK"
    obj.show_in_front = True
    for o2 in context.view_layer.objects.selected:
        if o2:
            o2.select_set(False)
    context.view_layer.objects.active = obj
    obj.select_set(True)
    bpy.ops.object.mode_set(mode="EDIT")
    enfants = {i: [k for k, o in enumerate(os_) if o["Parent"] == i] for i in range(len(os_))}
    os_b = []
    for i, o in enumerate(os_):
        eb = donnees.edit_bones.new(o["Nom"])
        g = globales[i]
        # longueur affichée seulement : on ignore les os auxiliaires lointains (cible de regard à 1,6 m sous Head)
        long_ = max((l for k in enfants[i] if (l := Vector(os_[k]["LocalPosition"]).length) <= LONGUEUR_MAX), default=0.0)
        if not long_ and enfants[i]:
            long_ = LONGUEUR_DEFAUT
        eb.head = (0, 0, 0); eb.tail = (0, max(long_, LONGUEUR_MIN), 0)
        eb.matrix = g @ C.to_4x4()
        eb.length = max(long_, LONGUEUR_MIN)
        os_b.append(eb)
    for i, o in enumerate(os_):
        if o["Parent"] is not None:
            os_b[i].parent = os_b[o["Parent"]]
    bpy.ops.object.mode_set(mode="OBJECT")
    for pb in obj.pose.bones:
        pb.rotation_mode = "QUATERNION"
    return obj


# ---------------------------------------------------------------- animation

def _courbe(action, obj, chemin, index, groupe):
    try:  # Blender 4.4+ (actions à emplacements)
        return action.fcurve_ensure_for_datablock(obj, chemin, index=index, group_name=groupe)
    except AttributeError:
        return action.fcurves.new(chemin, index=index, action_group=groupe)


def _poser(fc, images, valeurs):
    fc.keyframe_points.add(len(images))
    co = []
    for f, v in zip(images, valeurs):
        co += [f, v]
    fc.keyframe_points.foreach_set("co", co)
    fc.keyframe_points.foreach_set("interpolation", [bpy.types.Keyframe.bl_rna.properties["interpolation"].enum_items["LINEAR"].value] * len(images))
    fc.update()


def retirer_autres(nom_armature):
    """Une seule armature à la fois : retire de la scène celles d'autres jeux qui portent une animation AC
    (sinon Arno et Ezio jouent deux animations en même temps)."""
    for o in list(bpy.data.objects):
        a = o.animation_data.action if o.type == "ARMATURE" and o.animation_data else None
        if o.name != nom_armature and a is not None and "acanim_json" in a:
            donnees = o.data
            bpy.data.objects.remove(o)
            if donnees and not donnees.users:
                bpy.data.armatures.remove(donnees)


def ouvrir(context, sq, anim, nom_armature):
    retirer_autres(nom_armature)
    obj = armature(context, sq, nom_armature)
    par_id = {o["Id"]: (i, o) for i, o in enumerate(sq["Os"])}
    action = bpy.data.actions.get(anim["Name"])
    if action:
        bpy.data.actions.remove(action)
    action = bpy.data.actions.new(anim["Name"])
    if obj.animation_data is None:
        obj.animation_data_create()
    obj.animation_data.action = action
    action["acanim_json"] = json.dumps(anim)  # original, pour réécrire les pistes non éditables à l'identique
    for pb in obj.pose.bones:
        pb.location = (0, 0, 0); pb.rotation_quaternion = (1, 0, 0, 0); pb.scale = (1, 1, 1)
    rot = pos = lecture_seule = absentes = ignorees = 0
    derniere = 0
    lire_hex = jeux.profil(sq).lire_hex
    # Piste « 0 » (déplacement du personnage, root motion) : portée par l'objet armature lui-même.
    obj.rotation_mode = "QUATERNION"
    obj.location = (0, 0, 0); obj.rotation_quaternion = (1, 0, 0, 0)
    racine = 0
    for t in anim["Tracks"]:
        if t["TrackID"] == RACINE:
            cles = t.get("Keyframes")
            if cles is None and "PreserveHex" in t:
                cles = lire_hex(t["PreserveHex"])
            if cles:
                images = [k["Frame"] for k in cles]
                derniere = max(derniere, images[-1])
                if "LocalRotation" in cles[0]:
                    qs, prec = [], None
                    for k in cles:
                        q = q_jeu(k["LocalRotation"])
                        if prec is not None and prec.dot(q) < 0:
                            q.negate()
                        qs.append(q); prec = q
                    for c in range(4):
                        _poser(_courbe(action, obj, "rotation_quaternion", c, "Racine"), images, [q[c] for q in qs])
                else:
                    for c in range(3):
                        _poser(_courbe(action, obj, "location", c, "Racine"), images, [k["LocalPosition"][c] for k in cles])
                racine += 1
            continue
        if t["TrackID"] not in par_id:
            absentes += 1
            continue
        i, o = par_id[t["TrackID"]]
        nom = o["Nom"]
        cles = t.get("Keyframes")
        if cles is None and "PreserveHex" in t:
            cles = lire_hex(t["PreserveHex"])
            if cles:
                lecture_seule += 1
        if not cles:
            ignorees += 1
            continue
        images = [k["Frame"] for k in cles]
        derniere = max(derniere, images[-1])
        chemin = f'pose.bones["{nom}"]'
        if "LocalRotation" in cles[0]:
            r_inv = q_jeu(o["LocalRotation"]).to_matrix().inverted()
            qs, prec = [], None
            for k in cles:
                q = (C_INV @ r_inv @ q_jeu(k["LocalRotation"]).to_matrix() @ C).to_quaternion()
                if prec is not None and prec.dot(q) < 0:
                    q.negate()
                qs.append(q); prec = q
            for c in range(4):
                _poser(_courbe(action, obj, chemin + ".rotation_quaternion", c, nom), images, [q[c] for q in qs])
            rot += 1
        else:
            r_inv = q_jeu(o["LocalRotation"]).to_matrix().inverted()
            t_r = Vector(o["LocalPosition"])
            vs = [C_INV @ r_inv @ (Vector(k["LocalPosition"]) - t_r) for k in cles]
            for c in range(3):
                _poser(_courbe(action, obj, chemin + ".location", c, nom), images, [v[c] for v in vs])
            pos += 1
    sc = context.scene
    # Les clés sont en unités du fichier (Duration × 60). À l'usage, ces animations semblent
    # deux fois plus lentes qu'à 60/s, comme le visualiseur et l'éditeur web : Blender les joue donc à 30/s.
    sc.render.fps = FPS_LECTURE
    sc.render.fps_base = 1.0
    sc.sync_mode = "AUDIO_SYNC"  # lecture en temps réel (saute des images si l'ordinateur est trop lent)
    sc.frame_start = 0
    sc.frame_end = max(derniere, round(anim.get("Duration", 0) * FPS))  # en unités du fichier
    sc.frame_set(0)
    bilan = _("{} rotations, {} positions", rot, pos)
    if lecture_seule:
        bilan += _(", {} charnières (lecture seule)", lecture_seule)
    if ignorees:
        bilan += _(", {} pistes non décodées", ignorees)
    if racine:
        bilan += _(", déplacement sur l'objet")
    return bilan


# ---------------------------------------------------------------- retour vers le JSON

def _valeur(action, obj, chemin, index, image):
    for fc in getattr(action, "fcurves", None) or []:
        if fc.data_path == chemin and fc.array_index == index:
            return fc.evaluate(image)
    try:  # Blender 4.4+ : courbes rangées dans les calques de l'action
        for calque in action.layers:
            for bande in calque.strips:
                cb = bande.channelbag(obj.animation_data.action_slot)
                if cb:
                    fc = cb.fcurves.find(chemin, index=index)
                    if fc:
                        return fc.evaluate(image)
    except AttributeError:
        pass
    return None


def _images(action, obj, chemin):
    """Images clés de toutes les courbes de ce chemin."""
    courbes = list(getattr(action, "fcurves", None) or [])
    try:
        for calque in action.layers:
            for bande in calque.strips:
                cb = bande.channelbag(obj.animation_data.action_slot)
                if cb:
                    courbes += list(cb.fcurves)
    except AttributeError:
        pass
    return sorted({round(k.co[0]) for fc in courbes if fc.data_path == chemin for k in fc.keyframe_points})


def exporter(obj, sq):
    """Reconstruit le JSON AC-Animations/1 depuis l'action de l'armature.

    Pistes décodées : clés relues dans Blender (inverse de ouvrir) ; pistes en hexadécimal : recopiées telles quelles.
    """
    action = obj.animation_data.action if obj and obj.animation_data else None
    if action is None or "acanim_json" not in action:
        raise RuntimeError(_("Aucune animation AC ouverte sur l'armature"))
    anim = json.loads(action["acanim_json"])
    par_id = {o["Id"]: o for o in sq["Os"]}
    for t in anim["Tracks"]:
        if t["TrackID"] == RACINE and "Keyframes" in t:
            _exporter_racine(action, obj, t)
            continue
        o = par_id.get(t["TrackID"])
        if o is None or "Keyframes" not in t:
            continue
        nom = o["Nom"]
        cle = "LocalRotation" if "LocalRotation" in t["Keyframes"][0] else "LocalPosition"
        chemin = f'pose.bones["{nom}"].' + ("rotation_quaternion" if cle == "LocalRotation" else "location")
        images = _images(action, obj, chemin)
        if not images:
            continue
        r_r = q_jeu(o["LocalRotation"]).to_matrix()
        orig = {k["Frame"]: k[cle] for k in t["Keyframes"]}
        cles = []
        for f in images:
            if cle == "LocalRotation":
                q = Quaternion([_valeur(action, obj, chemin, c, f) for c in range(4)]).normalized()
                g = (r_r @ C @ q.to_matrix() @ C_INV).to_quaternion()
                # même signe que la clé d'origine à cette image (q et −q sont la même rotation), sinon continuité
                p = orig.get(f) or (cles[-1][cle] if cles else t["Keyframes"][0][cle])
                if True:
                    if p[0] * g.x + p[1] * g.y + p[2] * g.z + p[3] * g.w < 0:
                        g.negate()
                cles.append({"Frame": f, cle: [g.x, g.y, g.z, g.w]})
            else:
                v = Vector([_valeur(action, obj, chemin, c, f) for c in range(3)])
                p = r_r @ C @ v + Vector(o["LocalPosition"])
                cles.append({"Frame": f, cle: [p.x, p.y, p.z]})
        t["Keyframes"] = cles
    return anim


def _exporter_racine(action, obj, t):
    """Piste « 0 » : relue sur l'objet armature (location / rotation_quaternion), repère du jeu = repère de l'objet."""
    cle = "LocalRotation" if "LocalRotation" in t["Keyframes"][0] else "LocalPosition"
    chemin = "rotation_quaternion" if cle == "LocalRotation" else "location"
    images = _images(action, obj, chemin)
    if not images:
        return
    orig = {k["Frame"]: k[cle] for k in t["Keyframes"]}
    cles = []
    for f in images:
        if cle == "LocalRotation":
            q = Quaternion([_valeur(action, obj, chemin, c, f) for c in range(4)]).normalized()
            p = orig.get(f) or (cles[-1][cle] if cles else t["Keyframes"][0][cle])
            v = [q.x, q.y, q.z, q.w]
            if sum(a * b for a, b in zip(p, v)) < 0:
                v = [-x for x in v]
            cles.append({"Frame": f, cle: v})
        else:
            cles.append({"Frame": f, cle: [_valeur(action, obj, chemin, c, f) for c in range(3)]})
    t["Keyframes"] = cles
