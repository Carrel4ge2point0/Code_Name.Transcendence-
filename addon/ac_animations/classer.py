"""Classe les animations par entité et par type de mouvement, d'après leur nom.

Usage : python3 classer.py DOSSIER_TRAVAIL (aussi appelé par l'add-on)  -> écrit classement.tsv (nom, entite, categorie, sous_categorie)
Règles par mots-clés, dans l'ordre : la première qui correspond gagne.
"""
import re, sys, os
from collections import Counter

def mots(nom):
    return set(w.lower() for w in re.split(r"[_\s]+", nom) if w)

def a(n, *cles):
    low = n.lower()
    return any(c in low for c in cles)

ANIMAUX = ["horse", "camel", "raven", "eagle", "enkidu", "dog", "cat", "goat", "sheep", "donkey", "chicken",
           "bird", "lion", "cheetah", "hyena", "crocodile", "boar", "deer", "gazelle", "ox", "cow", "pigeon", "fish", "rat", "snake", "monkey"]

# Personnage joué selon le jeu du dossier de travail (« Jeu » de squelette.json ; Mirage par défaut).
JOUEURS = {"mirage": "Basim", "origins": "Bayek", "valhalla": "Eivor", "unity": "Arno", "revelations": "Ezio", "brotherhood": "Ezio"}
JOUEUR = "Basim"

def entite(n):
    m = mots(n); low = n.lower()
    if "ride" in m:
        if "passenger" in m: return "PNJ passager (monture)"
        b = "chameau" if "camel" in low else "cheval" if "horse" in low else "monture"
        return f"Monture ({b})" if a(n, "_horse_", "_camel_") and not a(n, "driver", "rider") else f"Cavalier ({b})"
    if "animals" in m or any(x in m for x in ANIMAUX) and not a(n, "ride"):
        for x in ANIMAUX:
            if x in low: return f"Animal ({x})"
        return "Animal"
    if a(n, "boss", "djinn", "juno"): return "Boss / surnaturel"
    if any(low.endswith("_" + j.lower()) or f"_{j.lower()}_" in low for j in JOUEURS.values()): return f"{JOUEUR} (joueur)"
    if a(n, "layla"): return "Layla"
    if a(n, "spectator"): return "PNJ spectateur"
    if re.search(r"(^|_)(npc|pnt)(_|$)", low) or a(n, "_soldier_", "civilian", "_woman", "_women_", "female", "guard", "_kid_", "brute", "archer", "heavy", "crazy", "unconscious", "_revive"):
        return "PNJ"
    if a(n, "_player_", "assmale", "_fp_", "fp_", "ace_climb", "ack_climb", "inair", "passement", "wallrun", "zipline", "_hang_", "mantle", "_beam_", "ladder", "_swim"):
        return f"{JOUEUR} (joueur)"
    if low.startswith(("stand_", "headgesture", "sitbench", "lean_", "kneel", "lookat", "handposes", "duplicate_stand")):
        return "Personnage (dialogue/gestuelle)"
    if a(n, "_ds_", "_cs_", "choreo", "cinematic", "ma3", "ma5", "ing_"):
        return "Cinématique"
    if "fight" in m or "assassinate" in m: return "Combattant (joueur ou PNJ)"
    return "Humain (indéterminé)"

CATS = [  # (catégorie, sous-catégorie, mots-clés)
    ("Combat", "Assassinat", ["assassin", "fatality", "takedown", "kill"]),
    ("Combat", "Réaction / blessure", ["hurt", "hit", "react", "stagger", "knockdown", "death", "dying", "_die"]),
    ("Combat", "Arc / tir", ["arrow", "shoot", "archer", "bow", "slinger", "throw", "dart", "knife"]),
    ("Combat", "Parade / esquive", ["parry", "deflect", "dodge", "block", "strafedash"]),
    ("Combat", "Attaque / général", ["fight", "attack", "combat", "sword", "dualwield", "polearm", "ability", "brawl", "duel", "shield"]),
    ("Monture", "", ["ride", "_horse", "_camel", "mount"]),
    ("Parkour", "Escalade / suspension", ["climb", "hang", "ledge", "ladder", "mantle", "wallrun", "shimmy", "corner"]),
    ("Parkour", "Saut / chute / réception", ["inair", "leap", "jump", "fall", "landing", "reception", "haystack", "dive"]),
    ("Parkour", "Franchissement", ["passement", "vault", "beam", "pole", "zipline", "swing", "pythagoras"]),
    ("Nage", "", ["swim", "naval", "boat", "water"]),
    ("Infiltration", "", ["crouch", "stealth", "hide", "sneak", "whistle", "blend", "eagle", "eaglevision", "suspicious", "search", "investigat"]),
    ("Interaction / objets", "", ["carry", "torch", "pickup", "pick", "loot", "open", "chest", "door", "giveobject", "drop", "lever", "push", "pull", "lockpick"]),
    ("Vie quotidienne (PNJ)", "", ["gps", "sit", "sleep", "rest", "lie", "kneel", "lean", "work", "eat", "drink", "pray", "spectator", "chat", "talk", "sell", "merchant", "cheer", "boo", "imprisoned", "puke", "cold", "panick", "flee", "cower"]),
    ("Réactions / émotions", "", ["cough", "curious", "scared", "angry", "laugh", "shock", "stunned", "alerted", "confused", "distrust", "mercy", "applaud", "sick", "propagate", "tasktransfer", "unconscious", "revive", "protectfromfire", "examine", "avoid", "cover", "peek"]),
    ("Dialogue / gestuelle", "", ["gesture", "headgesture", "lookat", "handposes", "stand_ad", "stand_hbb", "_gst_", "idle", "casual", "formal", "decided"]),
    ("Cinématique", "", ["_ds_", "_cs_", "choreo", "syncaction", "cine"]),
    ("Déplacement", "", ["walk", "run", "sprint", "jog", "turn", "nav", "start", "stop", "strafe", "step", "locomotion", "move", "prenav", "baseset", "onground"]),
]

def categorie(n):
    if entite(n).startswith("Animal"):
        return "Comportement animal", ""
    low = "_" + n.lower() + "_"
    for c, s, cles in CATS:
        if any(k in low for k in cles):
            return c, s
    return "Autre", ""

def main(travail):
    global JOUEUR
    try:
        import json
        with open(os.path.join(travail, "squelette.json"), encoding="utf-8") as f:
            JOUEUR = JOUEURS.get(str(json.load(f).get("Jeu", "mirage")).lower(), "Basim")
    except (OSError, ValueError):
        JOUEUR = "Basim"
    noms = []
    for l in open(os.path.join(travail, "mesure.tsv"), encoding="utf-8").read().splitlines()[1:]:
        nom, etat = (l.split("\t") + [""])[:2]
        if nom and re.match(r"ok [1-9]", etat):
            noms.append(nom)
    sortie = os.path.join(travail, "classement.tsv")
    stat_e, stat_c = Counter(), Counter()
    with open(sortie, "w", encoding="utf-8") as f:
        f.write("nom\tentite\tcategorie\tsous_categorie\n")
        for n in sorted(set(noms)):
            e = entite(n); c, s = categorie(n)
            stat_e[e] += 1; stat_c[(c, s)] += 1
            f.write(f"{n}\t{e}\t{c}\t{s}\n")
    print(len(set(noms)), "animations classées ->", sortie)
    print("\nEntités :"); [print(f"{v:6} {k}") for k, v in stat_e.most_common()]
    print("\nCatégories :"); [print(f"{v:6} {c}{' / ' + s if s else ''}") for (c, s), v in sorted(stat_c.items())]

if __name__ == "__main__":
    main(sys.argv[1])
