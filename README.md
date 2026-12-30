<div align="center">

![BitVice: crypto mining inside GTA VI](docs/images/cover.jpg)

![version 0.6.0](https://img.shields.io/badge/version-0.6.0-f7931a?style=for-the-badge)
![GTA VI 1.0.2.1](https://img.shields.io/badge/GTA_VI-1.0.2.1-5b1a73?style=for-the-badge)
![VISE 1.0.0 or newer](https://img.shields.io/badge/VISE-1.0.0%2B-5b1a73?style=for-the-badge)
![13 languages](https://img.shields.io/badge/languages-13-5b1a73?style=for-the-badge)
![MIT license](https://img.shields.io/badge/license-MIT-32194c?style=for-the-badge)

**[Download](https://github.com/pdkomito/bitvice-gta6/releases/latest)** · [Install](#install) · [How to play](#how-to-play) · [Troubleshooting](#not-working) · [Contribute](#contribute)

</div>

Buy graphics cards, set up mining rigs at home and mine crypto in story mode. You look after the power, the heat and the cards that burn out, and trade seven coins in an app inside the in-game phone, at prices that follow the real market.

![A mining rig running in a garage, with its graphics cards inside](docs/images/in-game.jpg)

## What it does

- **Four 3D graphics cards**, sold from the computer shelf in electronics stores.
- **One free card at the back of each store**, for whoever goes and takes it.
- **Up to four rigs**, six slots each, in any house, apartment or garage.
- **BitVice**, an app inside the in-game phone: coins, charts, rigs and the power bill.
- **Seven coins to buy and sell**: Bitcoin, Ethereum, Solana, XRP, Dogecoin, Litecoin and Ethereum Classic. [Real prices, livelier](#the-market).
- **Four coins to mine**, one per rig: Bitcoin, Dogecoin, Litecoin or Ethereum Classic. [The best one changes every day](#what-to-mine).
- **Power that depends on the district**: rich areas carry more load and charge more; poor areas are cheap, but the power goes out.
- **Real trouble**: tripped breakers, outages, heat, wear and burned cards, repaired at the store.
- **Everything lives in your save.** Load an older save and the mining goes back with it.

![BitVice on the in-game phone: the home page, Bitcoin with its chart, and a rig](docs/images/app-in-game.jpg)

It works with the keyboard, using the keys you set in the game, and with a controller, Xbox or PlayStation. The buttons on screen follow the one in your hands.

### In your language

The mod follows the language the game is set to: English, French, German, Italian, Spanish, Mexican Spanish, Brazilian Portuguese, Polish, Russian, Korean, Japanese, and Traditional and Simplified Chinese.

![The same screen in French, Portuguese, Russian, Japanese and Korean](docs/images/languages.jpg)

The translations have not been reviewed by native speakers yet. Found something odd? [Fixing it](core/lang/README.md) takes one line.

## Requirements

1. GTA VI 1.0.2.1, from your own copy of the game, which is not included.
2. [VISE](https://github.com/letilav0/VISE/releases) 1.0.0 or newer installed. Tested on 1.1.0.

Offline story mode only.

## Install

1. **Close the game** and back up your save folder.
2. Download `BitVice-0.6.0.zip` from [Releases](https://github.com/pdkomito/bitvice-gta6/releases/latest).
3. Open your VISE folder, the one with `vise_core.dll`.
4. Extract the ZIP there and let it merge the `plugins` and `mods` folders. You should have `plugins/bitvice.asi` and eight `bitvice_card_*` files in `mods/stream/addon`.
5. Start the game and load a save.

**Did it work?** `vise.log`, in the same folder, has the line `bitvice: version 0.6.0 loaded`, and the BitVice app is on the phone.

Coming from 0.4.1? Read [Update and remove](#update-and-remove) first.

## How to play

1. **Buy.** Go to Electric Boulevard, Super Friki Inc., ACPC or Simply Sound and pick **GRAPHICS CARDS** at the computer shelf. Get a mining rig and some cards.
2. **Place it.** Inside a house or garage, open the phone, then **BitVice → Rigs → Place here**, and choose the spot.
3. **Fill it and turn it on.** Walk up to the rig and interact. **CARDS** fills the slots; **CONTROLS** has the power switch, the coin to mine, cooling and moving.
4. **Trade.** What you mine lands in BitVice. In **Coins**, pick one to see its week, what you paid and your profit, then **Buy** or **Sell** 10%, 25%, 50% or all of it. Each trade costs 1%.
5. **Pay the power bill** in **BitVice → Power**. Three days without paying and the power is cut.

![The BitVice screens](docs/images/phone.jpg)

### The cards

![The four graphics cards](docs/images/cards.jpg)

| Card | Price | Hash rate | Power |
| --- | --- | --- | --- |
| Gecko 4G | $600 | 30 MH/s | 120 W |
| Gecko 8G | $1,500 | 70 MH/s | 200 W |
| Marlin 16G | $3,500 | 160 MH/s | 320 W |
| Marlin Ti 24G | $8,000 | 340 MH/s | 450 W |

Rigs cost $5,000, $12,000, $25,000 and $50,000, in that order.

Card prices follow the market, up to 20% above or below the table: when mining pays well, everyone wants a card. New cards, used ones and repairs move together, and the store shows the change of the day.

<table>
<tr>
<td><img src="docs/images/shop-cards.jpg" alt="Buying a graphics card"></td>
<td><img src="docs/images/rig-cards.jpg" alt="The cards inside a rig"></td>
</tr>
</table>

### A card for free

Each of the four stores keeps a graphics card in its backroom, on a workbench or on a server. Walk in, get close and take it as you would take anything else in the game: the card goes to your stored ones, ready for a rig. Another one shows up three to six game days later.

The mod adds no crime and no wanted level of its own: what the store and the police do about it is up to the game.

### The market

- Prices come from the real market every five minutes, and their moves are **five times larger** in the game: if a coin is 1% above its average of the week, in the game it is 5% above.
- A price in the game never leaves the range between half and twice the real one.
- **Without internet** the last prices stay, and the game moves them a little on its own. You can also turn it off in **BitVice → Coins → Live prices**.

### What to mine

Pick the coin of each rig in **BitVice → Rigs → Mine**, or at the rig, in **CONTROLS → Coin to mine**. The list shows what each one would make in a day.

- Each coin has a **difficulty** that changes every game day, from 80% to 125%. The best coin today may not be the best tomorrow.
- A coin above its average of the week pays more, and one below it pays less.
- Changing coins loses the block in progress. The bar **NEXT BLOCK** shows how far it is.
- Over the months it evens out: a card pays for itself in about the same time at any price of bitcoin.

### Power by district

| Area | A home can carry | Price | Outages |
| --- | --- | --- | --- |
| Rich | 3,200 W | higher | rare and short |
| Average | 2,000 W | normal | sometimes |
| Poor | 1,200 W | lower | frequent and long |

BitVice shows the local power before you place a rig. Rigs in the same home share one breaker.

### When something goes wrong

| What happened | What to do |
| --- | --- |
| **Breaker tripped** | Take cards out, then **CONTROLS → Reset breaker**. Resetting it while overloaded can burn a card. |
| **Power outage** | Wait. Mining resumes on its own and the phone tells you. |
| **Over 75 °C** | Upgrade the cooling. A hot rig earns less, draws more and wears its cards out. |
| **A card burned** | **CONTROLS → Take out for repair**, take it to the store's **REPAIR** tab and collect it there later. |
| **The apartment got locked** | **BitVice → Rigs**, pick the rig and choose **Box up**: it comes back to you with its cards. |

<table>
<tr>
<td><img src="docs/images/rig-breaker.jpg" alt="The controls of a rig with the breaker tripped"></td>
<td><img src="docs/images/shop-repair.jpg" alt="Repairing a card at the store"></td>
</tr>
</table>

## Good to know

- **The mod goes online for one thing:** reading public prices from `data-api.binance.vision`. The request has the ticker of the coin and nothing about you or your game. Turn it off in the app and nothing goes out.
- It is a game. No real money, wallet or account is involved, and nothing here is investment advice.
- Outages stop the mining, but street lights stay on.
- The mod does not check who owns a home: any house, apartment or garage works.
- In Korean, Japanese and Chinese, rig names are typed in Latin letters.
- The controller was tested with simulated input, not with a physical one yet. If a button does nothing, [open an issue](https://github.com/pdkomito/bitvice-gta6/issues/new/choose) and attach `vise.log`: it says where each button was heard from.

## Not working?

| Symptom | Check |
| --- | --- |
| BitVice is not on the phone | Look for `bitvice: version` in `vise.log`. If it is missing, `bitvice.asi` is not in `plugins`. |
| The app opens only some of the time | Update VISE to 1.0.0 or newer. Older versions lose track of the phone's home screen. |
| No cards inside the rig | `vise-vfs.asi` must be in `plugins`, not in `plugins/.disabled`. The rest of the mod works without it. |
| "Place here" refuses | You must be inside the home. Stores, hotels, motels and rooftops do not count. |
| The store will not sell | It has to be open. |
| The mod is in the wrong language | Look for `bitvice: language` in `vise.log` and send it in an issue. |

Still stuck? [Open an issue](https://github.com/pdkomito/bitvice-gta6/issues/new/choose), say what you did and attach `vise.log`.

## Update and remove

**Update from 0.4.1:** the files changed names, and the two versions must not run together. Close the game and delete `plugins/mineracao.asi` and the `mineracao_placa_*` files in `mods/stream/addon`. Then install as above. Your rigs, cards and coins come along with your save.

**Remove:** close the game, then delete `plugins/bitvice.asi` and the `bitvice_card_*` files in `mods/stream/addon`. Your saves still load.

## Contribute

Translations, fixes and ideas are welcome.

You need [Rust](https://www.rust-lang.org/tools/install) on Windows. There are no outside dependencies.

```powershell
cargo test --workspace
cargo build --release -p bitvice
```

Copy `target/release/bitvice.dll` to `plugins` as `bitvice.asi`. The tests run the whole mod in a fake game, without GTA VI and without going online.

| Folder | What is in it |
| --- | --- |
| [`core`](core) | The economy, the power, the save format and the screens. Nothing here knows the game. |
| [`core/lang`](core/lang) | The translations, one text file per language. [How to translate](core/lang/README.md). |
| [`plugin`](plugin) | The part that talks to the game through VISE. |
| [`tools`](tools) | Packs the fonts, icons and photos into `core/assets`. |

To look at the screens without the game: `cargo run --release -p bitvice-core --example screens -- fr` writes them to `preview/fr`. The 3D models come ready in the release ZIP.

## Credits and license

- Made by [pdkomito](https://github.com/pdkomito). Code under the [MIT license](LICENSE).
- LibertyCity: https://libertycity.net/user/pdk/
- [VISE](https://github.com/letilav0/VISE) by letilav0: the loader and the tool that converts the 3D models (MIT). The cards' meshes are the mod's own; the files use the structure and material of a game prop.
- Prices: Binance's public market data, under [its terms](https://github.com/binance/binance-public-data/blob/master/TERMS_AND_CONDITIONS.md) (CC BY-NC-SA 4.0), read by each player's copy and not included here. They only allow uses that make no money. Binance has no part in this mod and does not endorse it.
- Fonts: Outfit, Barlow Condensed, Figtree, Passion One, Manrope, Sofia Sans Condensed and Noto Sans JP, KR, SC and TC (SIL Open Font License). Full texts in [`licenses/`](licenses).

A free fan project, not affiliated with Rockstar Games or Take-Two Interactive. The graphics cards are fictional.
