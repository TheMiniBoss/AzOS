# Le socle Windows d'AzOS

Statut : validé le 29 décembre 2026, en construction.

## But

Donner à la future interface tout ce qu'elle doit savoir de Windows : fenêtres ouvertes, applications, son, réseau,
batterie, raccourcis. Le socle ne dessine rien et ne dépend pas de Veka. Il avance donc pendant que les manques
bloquants sont ajoutés à Veka.

## Ce qu'il fait

| Partie | Ce qu'elle donne | Fonctions de Windows |
|---|---|---|
| Fenêtres | la liste en direct, celle qui est active ; activer, réduire, fermer | `EnumWindows`, `SetWinEventHook`, DWM |
| Applications | les applications installées (Store compris), leurs icônes ; les lancer | dossier Applications du shell, `IShellItemImageFactory` |
| Son | volume, muet, changements en direct | `IAudioEndpointVolume` |
| Réseau et batterie | connecté ou non, niveau, en charge | `GetNetworkConnectivityHint`, `GetSystemPowerStatus` |
| Raccourcis | des raccourcis qui marchent partout | `RegisterHotKey` |
| Secours | un programme séparé qui lance AzOS, le surveille, et rend le bureau de Windows s'il ne démarre pas, plante ou se bloque | surveillance du processus |

## Ce qu'il ne fait pas

- Il ne masque pas la barre des tâches, ne touche pas au registre et ne remplace pas Explorer. Le programme de secours
  passe avant tout cela.
- Pas de DLL dans les autres applications, pas de droits d'administrateur.
- Pas encore les boutons de fenêtre d'AzOS dans les autres applications (Chrome et Discord compris). C'est prévu
  ensuite, en option expérimentale : `azos-windows` donnera déjà la position et l'état de chaque fenêtre.
- Pas encore la touche Windows seule, les icônes de notification, ni les aperçus de fenêtres.

## Prévu ensuite : ouvrir AzOS avant le bureau Windows

À l'ouverture de session, AzOS doit s'afficher en premier, sans que le bureau Windows apparaisse. C'est une option des
réglages, éteinte par défaut, qui arrive une fois la version 1 stable. Rien n'est écrit dans Windows pendant le socle.

1. L'option enregistre `azos-secours` comme interface de la session, pour cet utilisateur seulement :
   `HKCU\Software\Microsoft\Windows NT\CurrentVersion\Winlogon`, valeur `Shell`. L'ancienne valeur est gardée.
2. `azos-secours` lance AzOS et attend son signal « prêt ».
3. Une fois AzOS affiché, Explorer démarre caché, puis viennent les applications de démarrage.
4. Sans signal « prêt », ou après des plantages répétés, `azos-secours` remet l'ancienne valeur et ouvre le bureau Windows.
5. Éteindre l'option ou désinstaller AzOS remet aussi l'ancienne valeur.

Dernier recours, si l'écran reste noir : Ctrl+Alt+Suppr, Gestionnaire des tâches, exécuter `explorer.exe`.

À vérifier sur un vrai PC, d'abord avec un compte Windows de test : l'édition Famille (la règle officielle de Microsoft
pour changer d'interface ne cite que Pro, Enterprise, Education et IoT), l'absence de flash du bureau Windows quand
Explorer démarre caché, et le lancement des applications de démarrage une seule fois.

Conséquence pour le socle : `azos-secours` est conçu dès l'étape 4 pour lancer AzOS, pas seulement pour le surveiller.

## Approches

1. **Une bibliothèque dans le même programme que l'interface, et le secours à part (choisie).** Simple et rapide : les
   changements arrivent d'un fil de fond. Si l'interface plante, le socle tombe avec elle, d'où le secours séparé.
2. **Un service séparé qui parle à l'interface.** Il survit à un plantage de l'interface, mais il faut un protocole
   entre les deux et chaque clic fait un aller-retour. Trop lourd pour commencer.

## Organisation

- `crates/azos-core` : les types et les règles (quelle fenêtre va dans le Dock, comment regrouper par application).
  Aucun appel à Windows, donc testable partout.
- `crates/azos-windows` : les appels à Windows, un module par ligne du tableau.
- `crates/azos-secours` : le programme de secours.
- `crates/azos-sonde` : une commande qui affiche l'état en direct dans un terminal, pour vérifier le socle sans interface.

L'interface en `.vk` lira ces données par `App::host_system` et sera prévenue par `Refresher`, deux points d'entrée
que Veka a déjà.

## Ordre

1. Projet, tests automatiques sur Windows, `azos-sonde`.
2. Fenêtres.
3. Applications et icônes.
4. Secours.
5. Son, réseau, batterie, raccourcis.

## Vérification

- Les règles d'`azos-core` ont leurs tests. GitHub Actions construit et teste sur Windows à chaque changement.
- Certaines choses ne se voient que sur un vrai PC : après chaque étape, `azos-sonde` est à lancer sur le tien.
- Le socle est réussi si `azos-sonde` montre en direct les mêmes fenêtres que la barre des tâches, et si le secours
  rend le bureau quand on tue le programme qu'il surveille.
