# Ce qui manque à Veka pour AzOS

Relevé le 29 décembre 2026 sur Veka 0.126.13 (commit `e70d460`), en lisant le code. Rien n'a été essayé sur un PC Windows.
Les exemples sont des souhaits, pas une API existante. Coche un élément quand il est fait dans Veka.

## Bloquant pour la première version

### [ ] 1. Une fenêtre de shell
- **Ce qui manque** : dans `WindowDesc`, le niveau de la fenêtre (toujours devant, normal, tout au fond), « ne prend pas le focus au clic » et « absente de la barre des tâches et d'Alt+Tab ». Aujourd'hui, `veka-platform-windows` crée toujours une fenêtre d'application ordinaire.
- **Pourquoi** : la barre et le Dock restent devant. Un clic dessus ne doit pas retirer le clavier à l'application en cours. Le bureau reste derrière tout.
- **Exemple** : `WindowDesc::new("Dock").chrome(Chrome::transparent()).level(WindowLevel::TopMost).activates(false).in_task_switcher(false)`
- **Urgence** : bloquant.

### [ ] 2. Placer, montrer et cacher une fenêtre depuis le code
- **Ce qui manque** : une action publique pour déplacer, redimensionner, cacher et remontrer une fenêtre déjà ouverte. `PlatformWindow::set_frame` existe, mais une application n'y a pas accès (`WindowAction` ne propose que réduire, agrandir, fermer, plein écran et activer). La position est aussi absente de `VekaWindowDesc` en C.
- **Pourquoi** : suivre un changement de résolution, masquer le Dock automatiquement, rouvrir le lanceur sans recréer sa fenêtre.
- **Exemple** : `set_window_frame("dock", Rect::new(x, y, w, h)); hide_window("lanceur"); show_window("lanceur");`
- **Urgence** : bloquant.

## Bloquant pour une étape suivante

### [ ] 3. Les écrans
- **Ce qui manque** : la liste des écrans (cadre, zone libre, échelle, écran principal), un événement quand elle change, et une position de fenêtre relative à un écran. Les positions sont en points depuis l'écran principal, ce qui est ambigu quand les écrans n'ont pas la même échelle.
- **Pourquoi** : une barre et un fond par écran.
- **Exemple** : `for s in screens() { … WindowDesc::new("Barre").screen(s.id).position(Point::ZERO) }` et `.on_screens_change(|ecrans| …)`
- **Urgence** : bloquant pour plusieurs écrans, pas pour un seul.

### [ ] 4. Afficher une image vivante de Windows
- **Ce qui manque** : dans `App`, une image reliée à une texture Direct3D qui change à chaque image. Cela n'existe qu'en mode hôte (`Host::add_texture`, `veka_texture_from_native`). Avec `App`, il faut recopier des pixels RGBA.
- **Pourquoi** : aperçus des fenêtres dans le Dock, Alt+Tab et la vue d'ensemble.
- **Exemple** : `let apercu = LiveImage::from_d3d11_shared(handle, w, h); Image(apercu.image()); apercu.changed();`
- **Urgence** : bloquant pour la vue d'ensemble des fenêtres.

### [ ] 5. La poignée native d'une fenêtre
- **Ce qui manque** : obtenir le `HWND` d'une fenêtre ouverte par `App`.
- **Pourquoi** : AzOS doit exclure ses fenêtres de ses propres captures et les relier aux fonctions du système qui demandent un `HWND`.
- **Exemple** : `window_handle("dock") -> Option<RawWindowHandle>`
- **Urgence** : bloquant pour les aperçus et le verre du bureau.

## Non bloquant

### [ ] 6. Un verre qui voit le bureau
- **Ce qui manque** : un matériau (verre, Abstract Waves) qui déforme ce qui est derrière la fenêtre. La documentation de `SystemBackdrop` le dit : un verre de Veka ne lit que ce que Veka dessine. Acrylic et Mica existent, mais sans les vagues.
- **Pourquoi** : ton style sur le Dock et la barre, au-dessus du fond d'écran et des autres applications.
- **Exemple** : `Dock().material(.abstractWaves(source: .behindWindow))`, avec les éléments 4 et 5 comme base.
- **Urgence** : non bloquant (Acrylic en attendant).

### [ ] 7. Des menus qui sortent de la fenêtre
- **Ce qui manque** : `Menu`, `context_menu` et `popover` restent dans leur fenêtre (0.126.11 les fait défiler quand la place manque).
- **Pourquoi** : une barre de quelques dizaines de points ouvre des menus bien plus hauts.
- **Exemple** : `.context_menu(items).menu_placement(MenuPlacement::OwnWindow)`
- **Urgence** : non bloquant (une fenêtre transparente plus haute convient : Veka y laisse déjà passer les clics dans le vide).

### [ ] 8. Changer un état depuis un autre fil, en Rust
- **Ce qui manque** : `Refresher` ne réévalue que les vues `.vk`. Une vue écrite en Rust n'a pas d'équivalent.
- **Pourquoi** : fenêtres ouvertes, son, réseau et batterie changent hors du fil de l'interface.
- **Exemple** : `let envoyer = etat.sender(); std::thread::spawn(move || envoyer.set(valeur));`
- **Urgence** : non bloquant si l'interface d'AzOS est en `.vk`.

### [ ] 9. Glisser-déposer : déplacer, pas seulement copier
- **Ce qui manque** : l'effet « déplacer » ou « lien » avec les autres applications : un dépôt reçu ou envoyé ne peut être que « copier ».
- **Pourquoi** : le bureau et le gestionnaire de fichiers.
- **Exemple** : `.on_drop_with(|items, point| DropEffect::Move)`
- **Urgence** : non bloquant avant le gestionnaire de fichiers.

### [ ] 10. Plein écran sur Windows
- **Ce qui manque** : `WindowAction::ToggleFullscreen` ne fait rien sur Windows (noté « pas encore » dans le code).
- **Pourquoi** : lanceur plein écran, visionneuse, écran de verrouillage.
- **Exemple** : `WindowAction::ToggleFullscreen.perform()`
- **Urgence** : non bloquant (l'élément 2 permet de couvrir l'écran).
