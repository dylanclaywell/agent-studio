# Changelog

## [0.12.0](https://github.com/dylanclaywell/agent-studio/compare/agent-studio-v0.11.0...agent-studio-v0.12.0) (2026-12-18)


### Features

* add a chevron to Run with a menu of run configurations ([043ffed](https://github.com/dylanclaywell/agent-studio/commit/043ffedfaf73c44680f5295d2194f7caacda1db4))
* ask for review replies through reply_to_review and drop the reply block ([4d389b8](https://github.com/dylanclaywell/agent-studio/commit/4d389b8d30b79ee396176a340c76f3341b1b4fa0))
* edit run configurations in sections in the Run commands dialog ([61801ba](https://github.com/dylanclaywell/agent-studio/commit/61801ba0100159e735411513882ba1408c782cd6))
* key runs by configuration and list only started ones ([6253e33](https://github.com/dylanclaywell/agent-studio/commit/6253e33be982b1e8340e1340855dba8bd6781c7e))
* serve a reply_to_review tool to feature sessions ([4a837ef](https://github.com/dylanclaywell/agent-studio/commit/4a837ef695b29967c4e7b4ea326b32451c779066))
* show the agent's tool replies in their threads as they arrive ([734c4a1](https://github.com/dylanclaywell/agent-studio/commit/734c4a172116deeb79b7c058318432cd92c6f26b))
* store run configurations and start the default one ([53cd683](https://github.com/dylanclaywell/agent-studio/commit/53cd6838a629fb0008aa6693accd14eaf65d5462))
* **theme:** add design tokens and match Monaco and the terminal to them ([87c031d](https://github.com/dylanclaywell/agent-studio/commit/87c031dccb4304f1d4cfc4218a4c26a7072f6fee))
* **theme:** restyle the app shell and add session search ([378be42](https://github.com/dylanclaywell/agent-studio/commit/378be420cc4d372209bd25eaa231ef0e19da0388))
* **theme:** restyle the dashboard and backlog ([c0a4712](https://github.com/dylanclaywell/agent-studio/commit/c0a4712871151a871f9e4831634ae8f429a2b606))
* **theme:** restyle the dialogs and drop the old palette ([45b243d](https://github.com/dylanclaywell/agent-studio/commit/45b243d237a28f337194508fc6c535ee3d04dc53))
* **theme:** restyle the review screen and its threads ([8cf064a](https://github.com/dylanclaywell/agent-studio/commit/8cf064abe22d4dd1aee8ba19de63b9913bdd2785))
* **theme:** restyle the session view as floating panes ([bc780ff](https://github.com/dylanclaywell/agent-studio/commit/bc780ff9e31ba61d7a329faee5ee3400960534b8))


### Bug Fixes

* **review:** keep a thread's scroll position when its comments are redrawn ([d9ae4a8](https://github.com/dylanclaywell/agent-studio/commit/d9ae4a845f168f96c8ac7a2abdb15329a705ebc3))


### Performance

* **review:** open a review in one call, with git runs side by side ([bfd8263](https://github.com/dylanclaywell/agent-studio/commit/bfd8263c02887da769416877b5636b8fa6bdc2a8))
* **review:** place a review's comments with the changes it opens on ([2f69281](https://github.com/dylanclaywell/agent-studio/commit/2f69281b89f92da4a46225b5dba04408a45305ca))
* **review:** preload the diff editor while the app is idle ([3408452](https://github.com/dylanclaywell/agent-studio/commit/340845258fd97dbcc3b47f54f09113a0528e6e1e))
* **review:** read only the picked file when switching files ([1adbba3](https://github.com/dylanclaywell/agent-studio/commit/1adbba373376f10a380169c24983630b35254f6f))


### Chores

* **review:** time the review screen's git runs and loads ([40523ca](https://github.com/dylanclaywell/agent-studio/commit/40523cab65750581278263bac68bc9c0422b2ac0))

## [0.11.0](https://github.com/dylanclaywell/agent-studio/compare/agent-studio-v0.10.0...agent-studio-v0.11.0) (2026-12-17)


### Features

* keep review text when its file leaves the changes ([695bcd7](https://github.com/dylanclaywell/agent-studio/commit/695bcd7081de699534d21b18041febb142702952))
* keep text being typed in a review ([e31efa8](https://github.com/dylanclaywell/agent-studio/commit/e31efa84cafb06e4b79812724e39ebfba1fde466))
* open the matching view when a notification is clicked ([fab5299](https://github.com/dylanclaywell/agent-studio/commit/fab52998be4dfd0dca1d35e379ec44ceb9d55f78))
* remember each repository's open screen ([7593eee](https://github.com/dylanclaywell/agent-studio/commit/7593eeec5bc88451d67ad06cff0fd0e77226d49e))
* reopen a review where it was left ([3ce59ad](https://github.com/dylanclaywell/agent-studio/commit/3ce59ad741bacf17c73351b0d2088b076d149ab7))


### Bug Fixes

* keep the repository page header's buttons from colliding ([7c087eb](https://github.com/dylanclaywell/agent-studio/commit/7c087eb02e24154624ecb1ce6356754ee7c13acf))
* keep the review header's buttons from colliding ([480227a](https://github.com/dylanclaywell/agent-studio/commit/480227a1394e98f214bb598a3b0c4ce1d6a0c7d7))
* keep the terminal header's buttons from colliding ([f42279e](https://github.com/dylanclaywell/agent-studio/commit/f42279ed7cfd833492e88bbe2e993d9741a93764))
* stop a run command promptly at the batch file prompt ([23992a2](https://github.com/dylanclaywell/agent-studio/commit/23992a2a16bb6bef226ab0b00e7dd67810f81ff9))

## [0.10.0](https://github.com/dylanclaywell/agent-studio/compare/agent-studio-v0.9.0...agent-studio-v0.10.0) (2026-12-15)


### Features

* serve a stage_session tool to the project manager ([6b329a1](https://github.com/dylanclaywell/agent-studio/commit/6b329a1e539714be6ddaa347430f76a03a8968b1))
* show staged sessions on the dashboard and create from them ([8147972](https://github.com/dylanclaywell/agent-studio/commit/814797214eb8f06b2478879c1174c1f87d49b4e5))
* store the sessions the project manager stages ([3c25153](https://github.com/dylanclaywell/agent-studio/commit/3c251531a3f67b33a1fe1d00b1398a206849582b))
* tell the user when a session is staged ([5845564](https://github.com/dylanclaywell/agent-studio/commit/5845564f7ad179112022fcf58cd74928250f836a))

## [0.9.0](https://github.com/dylanclaywell/agent-studio/compare/agent-studio-v0.8.0...agent-studio-v0.9.0) (2026-12-14)


### Features

* copy the selection with Ctrl+C in the terminals ([3240abc](https://github.com/dylanclaywell/agent-studio/commit/3240abcdb04a4c1646528cdf236c98a8f2d58728))
* remove a repository from Agent Studio, refused while it has sessions ([ac494cd](https://github.com/dylanclaywell/agent-studio/commit/ac494cd7367e31413c9306ba397f9f33c6b9aaff))
* remove a repository from its header or the sidebar's right-click menu ([6f4fbeb](https://github.com/dylanclaywell/agent-studio/commit/6f4fbeb23d766da8a4f60af6281c23d59fea115a))
* run agents with a chosen Claude config folder, app-wide or per repository ([cb679df](https://github.com/dylanclaywell/agent-studio/commit/cb679df209cb49a5446c1d91cce507f712f7f9e2))
* set the Claude config folder in Settings and per repository ([e10e9d8](https://github.com/dylanclaywell/agent-studio/commit/e10e9d85b19e73c7f8fc8e21398c3e8719c35857))

## [0.8.0](https://github.com/dylanclaywell/agent-studio/compare/agent-studio-v0.7.0...agent-studio-v0.8.0) (2026-12-14)


### Features

* add a New project button that creates a folder with git set up ([2802c88](https://github.com/dylanclaywell/agent-studio/commit/2802c882c98e318e28e37e936899ea6a31fd3aeb))
* add the default planning skills for the agent-studio plugin ([#23](https://github.com/dylanclaywell/agent-studio/issues/23)) ([5cf5b49](https://github.com/dylanclaywell/agent-studio/commit/5cf5b49086abe8a5f36c268e0be5dc666e78c5a5))
* edit and reset the planning skills in Settings ([#23](https://github.com/dylanclaywell/agent-studio/issues/23)) ([a3f8023](https://github.com/dylanclaywell/agent-studio/commit/a3f80236c084c93d96d7227898103793fdb1f042))
* install the planning plugin into app data and keep user edits across updates ([#23](https://github.com/dylanclaywell/agent-studio/issues/23)) ([b536942](https://github.com/dylanclaywell/agent-studio/commit/b5369429dc9620c4bbdeb8c547080c1f674975de))
* load the planning skills into feature sessions and pass the system prompt as a file ([#23](https://github.com/dylanclaywell/agent-studio/issues/23)) ([c97f251](https://github.com/dylanclaywell/agent-studio/commit/c97f251330888e16adc6fccd097cb1e796780a39))
* offer to set up git when adding a folder that isn't a repository ([49057ae](https://github.com/dylanclaywell/agent-studio/commit/49057aeebdb9f74927507a2e48987572df74efa8))
* open a changed file in VS Code from the review screen ([ee02105](https://github.com/dylanclaywell/agent-studio/commit/ee02105b1b610f124be6d4941f365a1d28c7a13e))
* open the session's folder in VS Code from the Open menu ([3931c21](https://github.com/dylanclaywell/agent-studio/commit/3931c2198eb0d38cfb6c1f5b01fa9a516b9957c6))
* start new feature sessions with the planning skill ([#23](https://github.com/dylanclaywell/agent-studio/issues/23)) ([6edbe73](https://github.com/dylanclaywell/agent-studio/commit/6edbe73a0a679a42d8a2a94a31ad1434e51d7fca))


### Bug Fixes

* let the mouse wheel scroll long comment threads in the diff ([a9d88a0](https://github.com/dylanclaywell/agent-studio/commit/a9d88a0361cf2696c8df57852e8e13eeff9cf342))
* use a crossed-out circle for the End agent button ([6538284](https://github.com/dylanclaywell/agent-studio/commit/6538284c2fa488c70109e58cbba0d3a387f0f12e))

## [0.7.0](https://github.com/dylanclaywell/agent-studio/compare/agent-studio-v0.6.0...agent-studio-v0.7.0) (2026-12-11)


### Features

* add "Send anyway" for a review held by input the outbox can't follow ([66d78c6](https://github.com/dylanclaywell/agent-studio/commit/66d78c61343e1ba95fccedb846e33ecb7d7329a3))
* block a terminal that /resume took into another session's conversation ([193a285](https://github.com/dylanclaywell/agent-studio/commit/193a285052827fdf61693af4180c602e4632e57d))
* show slice progress from the session's spec on its dashboard card ([#32](https://github.com/dylanclaywell/agent-studio/issues/32)) ([7807064](https://github.com/dylanclaywell/agent-studio/commit/78070641d7cb4d5bd59972dac8dabaca477bb772))


### Bug Fixes

* count typed and erased characters so Backspace doesn't hold a review ([b851669](https://github.com/dylanclaywell/agent-studio/commit/b851669bf40162eb95b3eae5c47d68a56b54082d))
* follow the terminal's conversation and transcript after /clear and /resume ([2ee6634](https://github.com/dylanclaywell/agent-studio/commit/2ee663485a60c86ef77756a95dfd4222bc9063a3))
* resume the conversation the terminal was last in ([9caa3e9](https://github.com/dylanclaywell/agent-studio/commit/9caa3e92565ae0f9cb02ffe29f76ecfe8d5d7bbc))

## [0.6.0](https://github.com/dylanclaywell/agent-studio/compare/agent-studio-v0.5.0...agent-studio-v0.6.0) (2026-12-11)


### Features

* add a Conversation view of a session's reviews and threads, replacing the outdated comments list ([d51e948](https://github.com/dylanclaywell/agent-studio/commit/d51e9485199579d611fe6344c7d57b2bfe01ad01))
* add Stop all to the Run panel, stopping every running command of the session ([29744a3](https://github.com/dylanclaywell/agent-studio/commit/29744a37fc2806acbc1d319d2663f0576c37f3eb))
* filter resolved threads, reopen them, and count unanswered ones in the Conversation view ([6209233](https://github.com/dylanclaywell/agent-studio/commit/620923325ff9d2b79c86ba6a6d3d5768804a8375))
* go back to the session list after ending the agent ([1d21638](https://github.com/dylanclaywell/agent-studio/commit/1d21638315d07832771e74e14f74a3781826e3d8))
* list a repository's running commands on its page, with Stop per command and Stop all across sessions ([12c3f71](https://github.com/dylanclaywell/agent-studio/commit/12c3f71314d6703af572d8b87c3a002a815f3913))
* list a session's reviews and reopen resolved comments ([dabf702](https://github.com/dylanclaywell/agent-studio/commit/dabf702ec7060f321c4bae226a2934263d72f7bf))
* record whether a submitted review was an approval ([b07885b](https://github.com/dylanclaywell/agent-studio/commit/b07885b3c51a4ba4df26f91e1823b08ddea3cd5b))


### Bug Fixes

* don't hold the store lock while placing review comments ([61dbdab](https://github.com/dylanclaywell/agent-studio/commit/61dbdab2989cd6f9a2d7e7fc5736d67105a0754a))
* don't hold the store lock while the comment commands run git ([af857b0](https://github.com/dylanclaywell/agent-studio/commit/af857b09e4fd12d6c9acffcb9dc921c382e77846))
* keep a session's status when ending an agent that's at rest ([fe1fae1](https://github.com/dylanclaywell/agent-studio/commit/fe1fae1694c4719a5f2d8cd6cb4661d14842eb0e))
* let git handle paths over 260 characters on Windows ([2010676](https://github.com/dylanclaywell/agent-studio/commit/2010676de09d3f79b77fba27d643d53b6fffd449))
* run the repository and session commands off the main thread, without the store locked during git ([6200f81](https://github.com/dylanclaywell/agent-studio/commit/6200f8188ad4aa4872f59539d4edbe3e27983ee2))
* show that a picked file is loading instead of leaving the last diff up ([d499bd0](https://github.com/dylanclaywell/agent-studio/commit/d499bd035368f7f434fbace22d5b5cbc098d5dd2))
* show the diff view's error, binary and too-large messages instead of the last file's diff ([33f03e4](https://github.com/dylanclaywell/agent-studio/commit/33f03e47512857cafc8e2ec314dde4218ccd7561))


### Performance

* read each change set and file once when placing review comments ([3725a7a](https://github.com/dylanclaywell/agent-studio/commit/3725a7a0aae0ebd6d4a34855d9dc9296a1d94d63))


### Refactors

* move the review thread card out of DiffView so other views can use it ([007e620](https://github.com/dylanclaywell/agent-studio/commit/007e620dbffcfed561286fff481433a91a4390ed))

## [0.5.0](https://github.com/dylanclaywell/agent-studio/compare/agent-studio-v0.4.0...agent-studio-v0.5.0) (2026-12-10)


### Features

* add a Windows Job Object helper for run commands ([2663976](https://github.com/dylanclaywell/agent-studio/commit/26639766f01cb94183c5cf3806880c3252c580c0))
* keep the New feature form open on a backdrop click while it holds work ([2ce7a7a](https://github.com/dylanclaywell/agent-studio/commit/2ce7a7a4425c80f1a225887fd1f41795a94ef79e))
* run dev commands inside the app, in a job, with stop and restart ([1874ab7](https://github.com/dylanclaywell/agent-studio/commit/1874ab779fb2b42da5823d4860c4f6d778c0a731))
* search and sort the backlog ([1a34cc0](https://github.com/dylanclaywell/agent-studio/commit/1a34cc0786b5a33498840fb065cf3b885b8c926d))
* show run commands in a resizable panel below the agent, replacing the Windows Terminal tabs ([29c5026](https://github.com/dylanclaywell/agent-studio/commit/29c5026943fc52846962a2424ad4caf1566f6142))


### Bug Fixes

* don't close a dialog when a text-selection drag ends on its backdrop ([ae38546](https://github.com/dylanclaywell/agent-studio/commit/ae385468a9db0cbaaf3314db02091b7e1103ffac))
* stop Monaco's button tooltips flashing and swallowing clicks at a UI scale above 100% ([68eff2e](https://github.com/dylanclaywell/agent-studio/commit/68eff2ec2e5036131c937550e8ea9309a54647d2))

## [0.4.0](https://github.com/dylanclaywell/agent-studio/compare/agent-studio-v0.3.0...agent-studio-v0.4.0) (2026-12-09)


### Features

* add a Run button to sessions and edit a repository's dev commands, with a folder picker, from its page ([69cd0e8](https://github.com/dylanclaywell/agent-studio/commit/69cd0e8e116cad67b5e27e7987ae363ec39cce4a))
* comment in any review range, pinned to the commit it was written on ([9009781](https://github.com/dylanclaywell/agent-studio/commit/9009781a612f2d5d9e8d98ff4f3e712da99f57f6))
* drag to resize the backlog detail pane, review file list and sidebar ([1eeb49e](https://github.com/dylanclaywell/agent-studio/commit/1eeb49e8cf7084e31667f16ffffca4bad957012e))
* drag to resize the Plan and Info panels ([6917c27](https://github.com/dylanclaywell/agent-studio/commit/6917c27b268fd781c0fe52fb0dd8f90fc9edf2e6))
* mark repositories with a session waiting on the user in the sidebar ([e2be243](https://github.com/dylanclaywell/agent-studio/commit/e2be24341b03ae82484b0cb121a34c90c7913b9e))
* pick which changes to review: all, uncommitted, or one commit ([27c10eb](https://github.com/dylanclaywell/agent-studio/commit/27c10ebaf4d3fe3f2bda5802da97732d2003b0f7))
* point to the Run tabs when a worktree's folder can't be deleted ([02a7bd2](https://github.com/dylanclaywell/agent-studio/commit/02a7bd2a1a3a3141e613479ddc357d98e8005979))
* read a session's changes by range: uncommitted, or one commit on the branch ([02b72a1](https://github.com/dylanclaywell/agent-studio/commit/02b72a16e2c3d0d0c4af241f90bc7e77ad56411f))
* show sessions as clickable cards and give the project manager its own block ([0df0791](https://github.com/dylanclaywell/agent-studio/commit/0df079152d6843307802e5bfddf82e662fb6e1df))
* show the Plan panel full size over the terminal ([694c7da](https://github.com/dylanclaywell/agent-studio/commit/694c7da3e2d8a81b275b9ec9291bd47681a11e2f))
* store a repository's dev commands and start them in Windows Terminal tabs ([c4ccf50](https://github.com/dylanclaywell/agent-studio/commit/c4ccf505847cf162a0676ec1d957eed80c30f45e))

## [0.3.0](https://github.com/dylanclaywell/agent-studio/compare/agent-studio-v0.2.1...agent-studio-v0.3.0) (2026-12-09)


### Features

* check for updates from a new Settings dialog ([3b3ebe2](https://github.com/dylanclaywell/agent-studio/commit/3b3ebe29b75915085b1fcd936db9d042e5f2c16e))
* choose light, dark or system appearance in a settings dialog ([08c5811](https://github.com/dylanclaywell/agent-studio/commit/08c58117512fffea5be5d9e49c540f4836ccb320))
* choose the accent colour in settings ([4643ad2](https://github.com/dylanclaywell/agent-studio/commit/4643ad24c425e85360133b048cd02ff738e437d4))
* choose the app's size in settings ([3c812ce](https://github.com/dylanclaywell/agent-studio/commit/3c812ce804d1f51834e9cc49295d010ce4961398))
* choose the terminal font and size from the installed fonts ([6a58640](https://github.com/dylanclaywell/agent-studio/commit/6a5864066c9cd40229fc13a2fa0a190b618f581c))
* draft a feature session's branch and first message from a backlog task ([93aa34d](https://github.com/dylanclaywell/agent-studio/commit/93aa34d9306013d6a9740a4c74d0bca1d9a0e994))
* navy and orange theme from the app icon ([b6c4cf5](https://github.com/dylanclaywell/agent-studio/commit/b6c4cf53d1edb805a6d9b03f62f8dee7dfcad1f2))
* open a session's shell, folder and scratchpad from an Open menu ([b9ef1de](https://github.com/dylanclaywell/agent-studio/commit/b9ef1de63dfef80bd8b9689edb650266f450a9aa))
* paste into the terminal with Ctrl+V and drop its context menu ([312b93d](https://github.com/dylanclaywell/agent-studio/commit/312b93de1b4306abca794efe3aeecd7a16f13340))
* start a feature session from a backlog task ([ab752ee](https://github.com/dylanclaywell/agent-studio/commit/ab752ee69b6e3881d84d58c6e8340267e8420933))
* start a feature session with a first message from its backlog task ([c9040f5](https://github.com/dylanclaywell/agent-studio/commit/c9040f564d7736329269f4e70a29426f09ce75bb))


### Bug Fixes

* keep dev builds' data apart from the installed app ([4708f42](https://github.com/dylanclaywell/agent-studio/commit/4708f42e8edf032f597d26c6960deb8b138e517c))

## [0.2.1](https://github.com/dylanclaywell/agent-studio/compare/agent-studio-v0.2.0...agent-studio-v0.2.1) (2026-12-08)


### Chores

* release 0.2.1 ([79c79a2](https://github.com/dylanclaywell/agent-studio/commit/79c79a2b0d1b057bd4570e7f8d65794f2c6b0f3f))

## [0.2.0](https://github.com/dylanclaywell/agent-studio/compare/agent-studio-v0.1.0...agent-studio-v0.2.0) (2026-12-08)


### Features

* add a project manager agent per repository ([bd7cf35](https://github.com/dylanclaywell/agent-studio/commit/bd7cf35700b1ccbd8292f3f2721eb5219366b7a2))
* add a review view listing a session's changed files ([39cdc88](https://github.com/dylanclaywell/agent-studio/commit/39cdc881e23292dbcd1ef3a6a7e030e84794c815))
* add an info panel with session details, settings files and loaded extensions ([58f1215](https://github.com/dylanclaywell/agent-studio/commit/58f121582bf0daa9846b27bb23785a68d4ba7b35))
* add attention service with persisted items and attention-changed events ([8f42c75](https://github.com/dylanclaywell/agent-studio/commit/8f42c75022091eee5ae18afeb18531b007519526))
* add chat composer, permission cards and mode switcher ([7d62415](https://github.com/dylanclaywell/agent-studio/commit/7d6241529ae2df70b7234284fe01388e89c78e0e))
* add chat model with Vitest and backend-generated event fixtures ([b05fcfb](https://github.com/dylanclaywell/agent-studio/commit/b05fcfbdba6c20127c2ad8c6f1da4df6bd8ae53f))
* add chat panel with live session events ([c7aec3e](https://github.com/dylanclaywell/agent-studio/commit/c7aec3e7ad33b5e3027db18892a85786d7951036))
* add CLI process connection with handshake and replay tests ([231b534](https://github.com/dylanclaywell/agent-studio/commit/231b534fde5d76e2559c707d6a37aa7102373acc))
* add icons and a Shell button that opens Windows Terminal in the worktree ([b68d75f](https://github.com/dylanclaywell/agent-studio/commit/b68d75f2e640fca5190959b44971458bda9aaa6e))
* add session controller with turn queue, permissions and status ([f140112](https://github.com/dylanclaywell/agent-studio/commit/f14011289abdbb4b89d67a32c91435e667f74ea2))
* add session dashboard with new-feature and remove dialogs ([48f00ad](https://github.com/dylanclaywell/agent-studio/commit/48f00add38790d80186014c8fb163cdc412c21ca))
* add session manager and wire sessions into Tauri commands and events ([ac19617](https://github.com/dylanclaywell/agent-studio/commit/ac19617447bc91999664e6553a9a68fd1907de0f))
* add SQLite store and repository registration ([9ba398a](https://github.com/dylanclaywell/agent-studio/commit/9ba398a16cf2ac0b60fe9bfe6e524550e15b1281))
* add stream-json protocol parser for the Claude CLI ([790108c](https://github.com/dylanclaywell/agent-studio/commit/790108cd847a25624a55dee663d939841c390875))
* add worktree provisioning with .worktreeinclude copy preview ([029f2f2](https://github.com/dylanclaywell/agent-studio/commit/029f2f26ba8cba18f55c6ddd68b4aa6d4c72e105))
* answer permissions and agent questions through attention items ([c433c5e](https://github.com/dylanclaywell/agent-studio/commit/c433c5e88165df67cf72b2538805a1335fcaaffc))
* approve a change set from the review screen ([82f6045](https://github.com/dylanclaywell/agent-studio/commit/82f60450863105c493e3518c3d05d22e855ed9cb))
* catch interrupts and rejected prompts from a terminal session's transcript ([7200460](https://github.com/dylanclaywell/agent-studio/commit/72004607c17866968a691ace85d9712192a43af2))
* compute a session's change set against its merge base ([3e4af3c](https://github.com/dylanclaywell/agent-studio/commit/3e4af3cbbad8880f5dc271ded2cf3665a1ffa2a6))
* draft review comments from the diff gutter, shown under their lines ([7d95a26](https://github.com/dylanclaywell/agent-studio/commit/7d95a26921e4db3715e881df489ac00a22ee08bf))
* drive a terminal session's status and attention items from its hooks ([1a526d6](https://github.com/dylanclaywell/agent-studio/commit/1a526d6b26a4e2d6d428b6a7d998c66a669acb9c))
* keep review comments as threads and track which turn answers them ([7d5f215](https://github.com/dylanclaywell/agent-studio/commit/7d5f215146bfeacbe24e340130173bd28a8616bd))
* let the repository sidebar collapse to give the open view the full window ([7318ffc](https://github.com/dylanclaywell/agent-studio/commit/7318ffc5fb8e3570176a1c3904723ee9f5823845))
* list and read spec files from a session's worktree ([292744d](https://github.com/dylanclaywell/agent-studio/commit/292744d6fdf1c718b0b148de8543a75454fbe28d))
* list dashboard sessions in a fixed order ([f5686e8](https://github.com/dylanclaywell/agent-studio/commit/f5686e8c4f866a62e2cabe702776df2d23f39211))
* list, open and create a session's Claude settings files ([cb99edb](https://github.com/dylanclaywell/agent-studio/commit/cb99edb44218c6cce003fd9afa7cc8a3ab0cff8c))
* notify about blocking attention items and count them in the window title ([2814d15](https://github.com/dylanclaywell/agent-studio/commit/2814d15a4b9b9172337a88aee84542213ba7ca31))
* notify when an agent's turn ends ([bf0c287](https://github.com/dylanclaywell/agent-studio/commit/bf0c287c3fc3e84f647de26cb12466b4647b3330))
* order the dashboard by attention with inline approval cards ([0a8c985](https://github.com/dylanclaywell/agent-studio/commit/0a8c985583f50f98e8aedf42a75d40558e43a62b))
* place review comments on their code as files change, or list them as outdated ([74b06dc](https://github.com/dylanclaywell/agent-studio/commit/74b06dc2862063a618fac3c8e7bd870330ec94e9))
* read a repository's backlog through drbacklog ([ae11ba2](https://github.com/dylanclaywell/agent-studio/commit/ae11ba232330b08d42f1018a52bc776acd820ded))
* read the agent's review replies onto their comments and let them be resolved ([479d36f](https://github.com/dylanclaywell/agent-studio/commit/479d36f711985a6dace0bf345ad9010c7a023cf2))
* rename a session's branch ([dbfc035](https://github.com/dylanclaywell/agent-studio/commit/dbfc035c6d8a2692d8e302a5c1783e5f3d0a7df7))
* reply in a review comment's thread, sent to the agent right away ([517d26f](https://github.com/dylanclaywell/agent-studio/commit/517d26f33eb2452b9f280f1a61cc49f05b721420))
* resolve the claude executable and build session launch commands ([7410ae3](https://github.com/dylanclaywell/agent-studio/commit/7410ae336f76cf9949d7a2e5d832c1acf4338b73))
* run a session's agent interactively in a pseudoterminal ([f3fa299](https://github.com/dylanclaywell/agent-studio/commit/f3fa299e1484c7f2d16dbd84b6eb66004d80cd7c))
* save each session's chat events so earlier conversation can be shown ([fb7e106](https://github.com/dylanclaywell/agent-studio/commit/fb7e106e04e25d57f2dcd330efeffdc07de78275))
* send reviews and thread replies into a session's terminal ([cb2dbce](https://github.com/dylanclaywell/agent-studio/commit/cb2dbceb95d739ed73bcc4b62588316bdeef8899))
* show a Monaco diff for each changed file with split and inline layouts ([0c6ee29](https://github.com/dylanclaywell/agent-studio/commit/0c6ee2943675c793f1c5f56d85e87e1f9a7d2a01))
* show a repository's backlog ([4fa8201](https://github.com/dylanclaywell/agent-studio/commit/4fa8201a67a5fcf652746e18c5d5f4f6543e7bad))
* show a session's agent in a terminal view ([775311e](https://github.com/dylanclaywell/agent-studio/commit/775311e6b5bd2d61aa0b9d06a5505027537bfdd5))
* show a session's earlier conversation when its chat is opened ([849b10b](https://github.com/dylanclaywell/agent-studio/commit/849b10b5c9a08cccdbb5c7086320794d043f5fed))
* show a submitted review in the chat as one compact entry ([66f68a5](https://github.com/dylanclaywell/agent-studio/commit/66f68a5c4b687bbf61a53f20d13955b33820457e))
* show backlog tasks in a list with a details panel, grouped by status or epic ([5e0bfd0](https://github.com/dylanclaywell/agent-studio/commit/5e0bfd0b26dab08127b6823e5c787c2ae97067bb))
* show review comments as GitHub-style threads with the agent's reply ([2b1df87](https://github.com/dylanclaywell/agent-studio/commit/2b1df8722f2fe728f6611866afc7ec0b57243808))
* show the session's spec in a plan panel beside the chat ([9d76fd9](https://github.com/dylanclaywell/agent-studio/commit/9d76fd92919c8179989d6cde08f5d0690c6ae694))
* store draft review comments anchored to a line range of a file's diff ([6a6bbe5](https://github.com/dylanclaywell/agent-studio/commit/6a6bbe593fd68d2daa1994824a1af90b485905a7))
* submit draft comments to the agent as one review message ([ab62a41](https://github.com/dylanclaywell/agent-studio/commit/ab62a41022d512d39efeb898426db21c5875c842))
* switch between a session's Agent and Review views with tabs ([b2524b6](https://github.com/dylanclaywell/agent-studio/commit/b2524b64aa6ec58dc5e4a3bb97fd063602afb35c))
* tell the agent the review reply conventions in its system prompt ([0e89a92](https://github.com/dylanclaywell/agent-studio/commit/0e89a927de1a8863a93959bad0d9fae03e67e5da))
* track session cost and recover live sessions on startup ([d64b993](https://github.com/dylanclaywell/agent-studio/commit/d64b99387065fcff00d96b17e7aa5caf938c131e))
* update the app from its GitHub releases ([d7b1c5c](https://github.com/dylanclaywell/agent-studio/commit/d7b1c5ce2c7f393de65b70670b3ce8d749abf50b))
* use the new app icon ([c2a6dfc](https://github.com/dylanclaywell/agent-studio/commit/c2a6dfced3f7536adfcbbb3731a260b0f747d813))
* write and edit review comments inline in the diff, under their lines ([a79a25c](https://github.com/dylanclaywell/agent-studio/commit/a79a25c8a09daf9410fa158c0d81ffbf69835bee))


### Bug Fixes

* kill an agent that closing its terminal doesn't end ([0dd1601](https://github.com/dylanclaywell/agent-studio/commit/0dd1601df464735661b5db03f527285777903988))
* number review comments across a session's reviews so each ID names one comment ([495bb7a](https://github.com/dylanclaywell/agent-studio/commit/495bb7abb3af3fdf263c773d3fa7b1e8cc1d6a46))
* save session state before emitting its event ([1f2f485](https://github.com/dylanclaywell/agent-studio/commit/1f2f485b9b1af184a51e20165eea44a3a3dfe27f))
* scrub user paths split across streamed tool input ([d3e94ce](https://github.com/dylanclaywell/agent-studio/commit/d3e94ceae4b7f8ef7c053601ea549bbcdce793ad))
* **worktree:** recover removal when the folder was in use ([026eca1](https://github.com/dylanclaywell/agent-studio/commit/026eca1597ea1d4d3de4d59e7e1634c76709d038))


### Refactors

* drop the plan-mode option in favor of skill-written specs ([dfc4364](https://github.com/dylanclaywell/agent-studio/commit/dfc43648ddb8a754fa51acc70fb50f50bff1deff))
* make the terminal a session's home and remove the chat view ([2574181](https://github.com/dylanclaywell/agent-studio/commit/2574181750ec4ffbec807b69e1d0d6dd44908417))
* remove the headless agent path ([a270c7c](https://github.com/dylanclaywell/agent-studio/commit/a270c7c667464b22f60cde13b1353cba4b4200a1))


### Chores

* scaffold Tauri 2 + Vue 3 + Tailwind app shell ([e2fce96](https://github.com/dylanclaywell/agent-studio/commit/e2fce9671eb9c055235e171c869c0fd29767bf85))
