"""Ce que l'add-on doit savoir de chaque jeu, au-delà du JSON commun (AC-Animations/1).

Tout le reste de l'add-on ne lit que le JSON commun et squelette.json. Pour un nouveau jeu :
créer `jeux/<nom>.py` avec
  - ARMATURE : nom de l'armature créée dans Blender ;
  - lire_hex(hexa) : lecture seule des pistes que le moteur garde en hexadécimal (« PreserveHex »),
    rendant une liste de clés {"Frame", "LocalRotation"|"LocalPosition"} ou None ;
puis l'ajouter à PROFILS. Le jeu est celui écrit par le moteur dans squelette.json (« Jeu »).
"""
from . import ac3, brotherhood, mirage, origins, revelations, unity, valhalla

PROFILS = {"ac3": ac3, "brotherhood": brotherhood, "mirage": mirage, "origins": origins, "revelations": revelations, "unity": unity, "valhalla": valhalla}


def profil(squelette):
    """Module du jeu de ce squelette (Mirage si le squelette ne le dit pas : anciens dossiers de travail)."""
    return PROFILS.get(str(squelette.get("Jeu", "mirage")).lower(), mirage)
