# DS2 Mod Loader

**Un remplaçant moderne de TexMod pour Dead Space 2.** Ajoute tes packs `.tpf` une fois, puis lance
le jeu comme d'habitude (Steam, application EA, raccourci) : les mods sont appliqués automatiquement.

*[English version](README.md)*

![DS2 Mod Loader](docs/screenshot-fr.png)

## Pourquoi

TexMod fonctionne, mais il doit encapsuler le jeu à chaque partie, il marche mal sur les Windows
récents et il ne sait pas garder plusieurs configurations de mods. DS2 Mod Loader fait le même travail
depuis l'intérieur du jeu :

- **Plus de TexMod au lancement.** Une petite `d3d9.dll` placée à côté du jeu remplace les textures
  au chargement. Lance le jeu d'où tu veux, les mods sont là.
- **Tes packs `.tpf` fonctionnent tels quels.** Aucune conversion.
- **Profils.** Plusieurs listes de mods (« Par défaut », « Hardcore HD », « Vanilla+ »…), un clic pour changer.
- **Ordre de chargement.** Monte ou descends les packs ; si deux packs remplacent la même texture,
  le plus bas l'emporte.
- **Désactiver sans rien désinstaller.** Pack par pack, ou tout d'un coup.
- **Trouve le jeu tout seul.** Bibliothèques Steam, application EA / Origin, puis recherche rapide sur tes disques.
- **7 langues.** Français, anglais, espagnol, allemand, italien, portugais, russe ; suit la langue de Windows.
- **Compatible ReShade.** Si une autre `d3d9.dll` est déjà là (ReShade, ENB…), elle est gardée et chargée
  après les mods : tu as les deux. Désactiver les mods la remet exactement comme avant.

## Prérequis

- Dead Space 2 sur PC (version Steam, application EA ou Origin).
- Windows 10 ou 11. L'app utilise Microsoft Edge WebView2, déjà présent sur les deux.

## Installation et utilisation

1. Télécharge `DS2ModLoader-x.y.z.zip` depuis la page [Releases](../../releases) (ou sur Nexus Mods)
   et extrais-le où tu veux. Rien à installer : c'est un seul `.exe`.
2. Lance **`DS2 Mod Loader.exe`**. Il cherche Dead Space 2 tout seul. S'il ne le trouve pas, clique sur
   **Choisir le dossier du jeu** et sélectionne le dossier qui contient `deadspace2.exe`.
3. Clique sur **+ Ajouter des .tpf**, ou glisse-dépose tes packs sur la fenêtre.
4. Clique sur **Lancer Dead Space 2**, ou lance simplement le jeu comme d'habitude.

Les packs ajoutés depuis l'extérieur du jeu sont copiés dans `Dead Space 2\dsmods\` : tu peux supprimer
tes téléchargements. Retirer un pack de tous les profils supprime cette copie.

### Désactiver ou désinstaller

- **Désactiver les mods** retire la `d3d9.dll` des mods du dossier du jeu (et remet ReShade à sa place si
  tu l'utilises) : le jeu démarre sans mods.
  **Activer les mods** ou **Lancer** la remet.
- Pour tout désinstaller : clique sur **Désactiver les mods**, supprime `dsmod.json`, `dsmod.log` et le
  dossier `dsmods` du dossier du jeu, puis supprime l'app.

## En cas de problème

| Problème | Solution |
|---|---|
| « Autre d3d9.dll détectée » | Un autre outil (ReShade, ENB…) utilise `d3d9.dll`. Clique sur **Activer les mods** ou **Lancer** : il est renommé `d3d9_chain.dll` et chargé après les mods. |
| ReShade a été mis à jour et les mods ne marchent plus | L'installeur de ReShade a remplacé `d3d9.dll`. Clique à nouveau sur **Activer les mods** : le nouveau ReShade est chaîné, l'ancien est gardé en `d3d9_chain.dll.bak`. |
| Une texture n'est pas remplacée | Ouvre `dsmod.log` dans le dossier du jeu : il liste chaque pack chargé et son nombre de textures. Un pack fait pour un autre jeu ou une autre version ne correspondra pas. |
| « Mise à jour de la DLL disponible » | L'app contient une `d3d9.dll` plus récente. Clique sur **Lancer** ou **Activer les mods**. |
| Un pack est « Illisible » | Le fichier est abîmé ou n'est pas un pack TexMod. Survole le libellé pour le détail. |

## Compiler

Le fonctionnement interne, la compilation et la structure du projet sont décrits dans le
[README anglais](README.md#how-it-works).

## Licence

[MIT](LICENSE). Dead Space est une marque d'Electronic Arts ; ce projet n'est ni affilié à EA ni approuvé par EA.
