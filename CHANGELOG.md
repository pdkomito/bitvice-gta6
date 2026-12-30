# Changelog

## 0.6.0

- **A graphics card at the back of each store**, in 3D, for whoever goes and takes it, with the game's own gesture. It joins your stored cards, and another one shows up three to six game days later.
- If the game refuses a payment, what was not paid for leaves the save right away.
- The notices on the phone fit in the two lines the game shows, in every language: the end of some of them was cut.
- A save made by 0.6.0 does not open in older versions.

## 0.5.2

- **BitVice now listens to the game's own controller actions**, so it should work with any controller the game accepts, PlayStation ones included. With some of them the app opened, but Back did not return to the phone.
- **The buttons on screen are the ones of your controller**, Xbox or PlayStation. You can go from keyboard to controller and back at any time.
- **The app opens even when VISE loses sight of the phone.** A second after some openings VISE could forget the phone in your hand, and the BitVice icon did nothing until you put it away.
- With a menu of BitVice open over the phone, the arrows no longer move the highlight of the phone behind it.
- With an Xbox controller, a program that presses keys for it, such as Steam, no longer gets in the way.
- **Fewer hitches:** reading your keys and looking for a controller no longer hold a frame, the phone's icons are asked for once instead of at every opening, and the save is read once instead of twice when the game loads.
- `vise.log` says where each button of the controller was heard from, and which part of the mod took long in a slow frame.

## 0.5.1

- **Choose what each rig mines:** Bitcoin, Dogecoin, Litecoin or Ethereum Classic, on the phone or at the rig, with what each would make in a day.
- **The difficulty of each coin changes every game day**, so the best one to mine changes too. Changing coins loses the block in progress.
- **Graphics card prices follow the market**, up to 20% up or down: new, used and repairs. Without internet they stay where they were.
- **Needs VISE 1.0.0 or newer.** Older versions lose track of the phone's home screen, and the app opens only some of the time.
- Putting the phone away and taking it out again right after no longer leaves the app dead: the phone waits up to three seconds and then opens.
- If something knocks the phone out of your hand with the app open, the app goes back to the phone instead of staying beside it until you close the game.
- In a shop, changing tabs with E no longer opens the shop's own shelf underneath, where the next key could buy something.
- Closing a menu with Left Ctrl no longer makes you crouch.
- While you type the name of a rig, P and M are only letters: they no longer open the pause menu and the map.
- A rig without cards no longer shows a load of "-0 W".
- Your rigs go on mining bitcoin until you change them. A save made by 0.5.1 does not open in older versions.

## 0.5.0

- **Seven coins to buy and sell:** Bitcoin, Ethereum, Solana, XRP, Dogecoin, Litecoin and Ethereum Classic.
- **Prices follow the real market**, read from the internet every five minutes, with moves five times larger. Without internet the last prices stay. It can be turned off in the app.
- **New pages in BitVice:** what everything is worth and how much it moved, the list of coins, and each coin with its chart of the week, what you paid and your profit.
- Buy and sell 10%, 25%, 50% or all, with the value next to it. Each trade costs 1%.
- Mining pays about the same at any price of bitcoin.
- Your mining carries over: the bitcoin you had stays, now at the new price. A save made by 0.5.0 does not open in older versions.

## 0.4.3

- **BitVice opens every time on the phone.** After closing the app, the icon could stop answering until the phone was put away.
- The arrows used inside the app no longer move the phone's home screen underneath.
- `vise.log` says which icon the phone highlights and how the app was opened.

## 0.4.2

- **The mod speaks 13 languages**, the same ones as the game, and follows the language the game is set to.
- District and shop names come from the game, in the player's language.
- The rig name keyboard has the letters of each language.
- The whole project is now in English: code, comments, files and page.
- The mod's file is now `bitvice.asi`. Delete the old files before updating: see [Update from 0.4.1](README.md#update-and-remove). Your mining stays in your saves.

## 0.4.1

First public version.

- **Power by district:** each home carries a certain load, with its own price and outages.
- **Breaker:** too much load shuts down everything in the home. Reset it at the rig, at the risk of burning a card.
- **Burned cards:** it happens suddenly, more often when a card is hot or worn.
- **Repairs at the shop:** pay when you leave the card and collect it at the same shop.
- **Rigs with a name and an address** in BitVice.
- **3D graphics cards** inside the rig.
- **Box up from the phone** the rig of an apartment that got locked.
