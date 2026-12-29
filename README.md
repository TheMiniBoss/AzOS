# AzOS

Un bureau pour Windows 11, dessiné avec [Veka](https://github.com/TheMiniBoss/Veka). Windows garde le noyau, les
pilotes et les applications ; AzOS remplace ce qu'on voit.

État : le socle est en construction. Son plan est dans [`docs/SOCLE.md`](docs/SOCLE.md).

## Règle

Veka s'utilise tel quel. On ne le modifie pas d'ici, on ne le copie pas et on ne contourne pas ses manques : on les
note dans [`VEKA_MANQUES.md`](VEKA_MANQUES.md).

## Essayer le socle

`azos-sonde` montre dans un terminal ce que le socle voit de Windows : `azos-sonde fenetres`, `azos-sonde suivre` pour
voir les changements en direct, `azos-sonde applis`, `azos-sonde etat` (son, réseau, batterie), `azos-sonde aide` pour
le reste. Seules `volume` et `muet` changent un réglage de Windows.
Le programme est joint à chaque passage de la CI (GitHub, onglet **Actions**, artefact `azos-socle`). Pour le construire :
`cargo run -p azos-sonde -- systeme`.

`azos-secours` lance un programme, le surveille, et rend le bureau Windows s'il échoue. Pour l'essayer sans AzOS :
`azos-secours patient.exe plante` (ou `bloque`, `muet`, `quitte`). Il ne modifie aucun réglage de Windows.
