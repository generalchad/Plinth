//! System and tools: the names this theme's apps go by.

use super::Known;

pub(super) const FILES: Known = Known {
    heading: "File managers and archives",
    names: "360zip; 7-zip*; 7zip; a43; advanced renamer*; altap salamander*; alzip*; \
            ant renamer*; ashampoo zip*; attribute changer*; b1 free archiver; bandizip*; \
            belvedere; bulk file changer; bulk rename utility*; bulkfilechanger; cubicexplorer; \
            directory opus*; diskinternals linux reader*; dolphin file manager; \
            double commander; dropit; duplicate commander; ef commander*; estsoft alzip; \
            explorer++; explorerxp; ext2 volume manager; ext2fsd*; extractnow; far manager*; \
            fastcopy; file explorer; file juggler*; file pilot; file shredder; \
            file viewer plus*; filebot; filemenu tools*; filepilot; files; files - dev; \
            files - preview; files - stable; files inspector; fileviewplus*; fman; \
            freecommander*; frigate; groupy*; hamster zip*; hao zip; haozip; hardlink*; \
            hashcheck*; hashmyfiles; hashtab; hfsexplorer; izarc*; junction*; jzip; keka; \
            krusader; link shell extension*; linux reader; locate32; machfs*; magic commander; \
            mucommander; multi commander*; multicommander; namexif; nanazip*; nexus file; \
            one commander; onecommander*; open salamander*; organize my files; paragon apfs*; \
            paragon extfs*; paragon hfs*; paragon ntfs*; peazip*; peek; power archiver*; \
            powerarchiver*; q-dir; qttabbar*; quick look; quicklook; rar; rename master; \
            renamer; roadkil's*; seer; sigma file manager*; spacedrive; speedcommander*; \
            stardock groupy*; stuffit*; symlink creator; tablacus explorer; teracopy*; \
            the unarchiver; total commander*; transmac*; uniextract*; universal extractor*; \
            universal viewer*; unreal commander*; unstoppable copier; winace*; winarchiver*; \
            windows explorer; windowtabs; winrar*; winzip*; xplorer2*; xplorer²*; xyplorer*; \
            yazi; zipeg; zipware",
    ids: &[
        "microsoft.m365companions_*!files",
        "microsoft.windows.explorer",
    ],
    programs: &[],
};

pub(super) const SECURITY: Known = Known {
    heading: "Security",
    names: "360 total security*; 360safe*; activclient*; ad-aware*; adaware*; adguard*; adlice*; \
            adlock*; adwcleaner*; aes crypt*; aescrypt*; aircrack*; avast*; avg*; avira*; \
            axcrypt*; bcwipe*; bestcrypt*; binisoft*; bitdefender*; bitlocker*; bitraser*; cain; \
            cain & abel*; carbon black*; cezurity*; clamav*; clamtk; clamwin*; combofix; \
            comodo*; configuredefender*; cortex xdr*; crowdstrike*; cryptomator*; \
            cryptoprevent*; cyberlock*; cylance*; defenderui*; digicert*; diskcryptor*; dr.web*; \
            emsisoft*; eraser; eset*; evorim*; f-secure*; famisafe*; file shredder*; \
            folder guard*; folder lock*; fort firewall*; g data*; gemalto*; ghostpress; \
            glasswire*; gnu privacy assistant; gpa; gpg4win*; gpgfrontend; greenbone*; \
            gridinsoft*; hard_configurator*; hashcat*; hat.sh; hitman pro*; hitmanpro*; \
            huorong*; ikarus*; immunet*; john the ripper; k7*; k9 web protection*; kaspersky*; \
            keyscrambler*; keystore explorer*; kleopatra*; little snitch; loaris*; maltego*; \
            malwarebytes*; manage bitlocker; mcafee*; metasploit*; microsoft defender*; \
            microsoft family safety; mobicip*; my lockbox*; nessus*; net nanny*; netlimiter*; \
            nmap*; nordlocker*; norton*; nortonlifelock*; novirusthanks*; o&o shutup10*; \
            openvas*; ophcrack*; osarmor*; osint*; panda; panda antivirus*; panda dome*; \
            panda free antivirus*; panda security*; pc matic*; peerblock*; pgp*; pi-hole*; \
            picocrypt*; portmaster*; privazer*; quick heal*; qustodio*; rising antivirus*; \
            rkill*; roguekiller*; safenet*; safing*; secure eraser*; sentinelone*; shutup10*; \
            simplewall; sophos*; spiderfoot; spybot*; spyhunter*; spyshelter*; stopad; \
            superantispyware*; symantec*; tdsskiller; tenable*; tencent pc manager*; thales*; \
            tinywall*; totalav*; trellix*; trend micro*; trojan remover*; truecrypt*; \
            veracrypt*; virustotal*; voodooshield*; voodoshield*; vt uploader; w10privacy*; \
            webroot*; windows defender*; windows firewall control*; windows security; \
            wise folder hider*; wondershare famisafe*; xca; yubico*; yubikey manager*; zemana*; \
            zenmap; zonealarm*",
    ids: &[
        "microsoft.sechealthui_*",
        "microsoft.windowsdefender*",
        "microsoftcorporationii.microsoftfamily_*",
    ],
    programs: &["secpol.msc", "wf.msc"],
};

pub(super) const PASSWORDS: Known = Known {
    heading: "Passwords and sign-in",
    names: "1password*; 2fas*; 2fast*; aegis; authpass*; authy*; avast passwords*; \
            avira password manager; bitdefender password manager*; bitwarden*; buttercup*; \
            clipperz; cyberark*; dashlane*; datavault*; devolutions password*; duo desktop; \
            duo device health*; efficient password manager*; elpass*; enpass*; ente auth*; \
            entrust*; ewallet*; f-secure id protection; f-secure key; google authenticator; \
            google password manager; gopass*; hashicorp vault; icloud passwords; \
            intuitive password; jumpcloud*; kaspersky password manager*; keepass*; keepassium; \
            keepassx; keepassxc*; keeper; keeper desktop*; keeper password*; keeweb*; keyguard; \
            lastpass*; logmeonce*; mcafee true key; microsoft authenticator; \
            minimalist password; msecure*; mseven*; nordpass*; norton password manager; okta*; \
            onelogin*; otp auth; padloc*; pass; passbolt*; passky*; password agent*; \
            password depot*; password manager pro*; password safe*; passwords; ping identity*; \
            pingid; proton authenticator*; proton pass*; psono; pwsafe; qtpass; raivo*; \
            roboform*; rsa securid*; safe in cloud*; safeincloud*; secret server*; securid*; \
            spb wallet; splashid*; step two; sticky password*; swifty; symantec vip*; teampass; \
            true key*; twilio authy*; vaultwarden; vip access; winauth*; yubico authenticator*; \
            yubikey*; zoho vault*",
    ids: &[],
    programs: &[],
};

pub(super) const BACKUP: Known = Known {
    heading: "Backup and sync",
    names: "4ddig*; acronis*; active backup for business agent; active@*; allway sync*; altaro*; \
            amanda; aomei backupper*; aomei data recovery*; arq*; ashampoo backup*; backblaze*; \
            backrest; backup and restore*; backup and sync; backup4all*; bacula*; borg; \
            borg backup*; borg desktop; borgbase*; bvckup*; carbonite*; casper; clonezilla*; \
            cobian*; crashplan*; create synchronicity; crucial acronis*; data rescue*; \
            deep freeze*; dirsyncpro; disk drill*; diskinternals*; dmde*; drive snapshot*; \
            drivedroid; driveimage xml*; duplicacy*; duplicati*; easeus data recovery*; \
            easeus todo backup*; easeus todo pctrans*; easyrecovery*; echosync; fbackup*; \
            file history; fonerecovery; freefilesync*; genie backup*; genie timeline*; \
            getdataback*; goodsync*; handy backup*; hdclone*; hetman*; hornetsecurity*; \
            ibackup*; idrive*; image for windows*; iperius backup*; isobuster*; \
            karen's replicator; kopia*; kopiaui; laplink*; livedrive*; macrium reflect*; \
            mailstore*; microsoft synctoy*; minitool partition recovery*; \
            minitool power data recovery*; minitool shadowmaker*; mozbackup*; mozy*; nakivo*; \
            netbak replicator*; norton ghost*; o&o autobackup*; o&o diskimage*; ocster*; \
            ontrack easyrecovery*; pandora recovery; paragon backup*; \
            paragon hard disk manager*; pcmover*; photorec*; previous version*; \
            prosoft data rescue*; puran file recovery; puresync*; qnap netbak*; qphotorec; \
            r-studio*; r-undelete*; realtimesync; reboot restore rx*; reclaime*; recoverit*; \
            recovery drive; recuva*; reflect; remo recover*; rescuezilla*; restic*; \
            restore point creator*; rollback rx*; runtime getdataback*; samsung data migration*; \
            seagate dashboard*; seagate toolkit*; second copy*; shadow defender*; \
            shadowexplorer*; stellar; stellar data recovery*; stellar phoenix*; \
            stellar photo recovery*; stellar repair*; stellar toolkit*; superflexible*; \
            symantec ghost*; syncback*; syncbackfree; syncbackpro; syncbackse; syncovery*; \
            synctoy*; synology active backup*; system restore; tenorshare*; terabyte*; \
            testdisk*; time freeze*; toolwiz*; ufs explorer*; undelete*; uranium backup*; \
            urbackup*; veeam*; vice versa pro*; viceversa*; vorta; wd backup*; wd smartware*; \
            windows backup; windows file recovery; wondershare recoverit*; xxclone*; zinstall*; \
            zoolz*",
    ids: &[],
    programs: &["recoverydrive.exe", "sdclt.exe"],
};

pub(super) const CLEANUP: Known = Known {
    heading: "Cleanup and disks",
    names: "abelssoft*; absolute uninstaller*; active disk editor*; adata ssd toolbox*; \
            advanced systemcare*; alldup*; anti-twin*; aomei partition assistant*; appbuster*; \
            arsenal image mounter*; ashampoo*; auslogics*; avast cleanup*; avg tuneup*; \
            bcuninstaller*; bleachbit*; bulk crap uninstaller*; ccleaner*; clean master*; \
            cleanmem*; cleanmypc*; crucial storage executive*; crystal security*; \
            crystaldiskinfo*; crystaldiskmark*; crystalisoft*; czkawka*; dataram ramdisk*; \
            defraggler*; defragment and optimize drives; disk cleanup; disk management; \
            diskboss*; diskcheckup*; diskeeper*; diskgenius*; disksavvy*; driver store explorer; \
            dupeguru*; duplicate cleaner*; dupscout*; dymaxio*; easeus partition master*; \
            eassos*; filelight; folder size*; foldersizes*; geek uninstaller*; glary*; gparted*; \
            grandperspective; gsmartcontrol*; hard disk sentinel*; hd tune*; hdat2; \
            hdd regenerator*; hdd scan*; hddscan*; hibit system information; hibit uninstaller*; \
            imdisk*; intel mas*; intel memory and storage tool*; intel ssd toolbox*; \
            intelligent standby list cleaner; iobit*; iolo*; islc; jkdefrag*; kcleaner; \
            kingston ssd manager*; kioxia ssd utility*; krokiet; macrorit*; mem reduct*; \
            memreduct; microsoft pc manager; minitool partition wizard*; mydefrag*; \
            niubi partition editor*; norton utilities*; o&o appbuster*; o&o defrag*; \
            ocz ssd utility*; paragon partition manager*; partition assistant*; \
            partition magic*; partitionmagic*; patchcleaner*; pc health check; pc manager; \
            perfectdisk*; primo ramdisk*; primocache*; privazer; puran defrag*; ram cleaner*; \
            ramdisk configuration; rapr; revo registry cleaner*; revo uninstaller*; \
            samsung magician*; sandisk dashboard*; sandisk memory zone*; sandisk ssd dashboard*; \
            seagate seatools*; seatools*; smart defrag*; smartmontools*; softperfect ram disk*; \
            solidigm storage tool*; space radar*; spacemonger*; spacesniffer*; spinrite; ssd-z*; \
            ssdfresh*; storage sense; system mechanic*; toshiba storage diagnostic tool*; \
            total uninstall*; treesize*; tuneup utilities*; ultradefrag*; ultrauninstaller*; \
            uninstall tool*; uninstallview; victoria; wd dashboard*; wd discovery*; \
            wd drive utilities*; wd security*; wd ssd dashboard; western digital dashboard*; \
            western digital ssd dashboard*; winaero disk; windirstat*; windows pc health check; \
            wise care 365*; wise disk cleaner*; wise duplicate finder*; wise memory optimizer*; \
            wise program uninstaller*; wise registry cleaner*; wiztree*; your uninstaller*; \
            zsoft uninstaller",
    ids: &[],
    programs: &["cleanmgr.exe", "dfrgui.exe", "diskmgmt.msc"],
};

pub(super) const HARDWARE: Known = Known {
    heading: "Hardware and benchmarks",
    names: "3dmark*; aida64*; amd ryzen master*; antutu*; aorus engine*; app center; aquamark*; \
            argus monitor*; as ssd; as ssd benchmark*; asrock*; asus gpu tweak*; \
            atto disk benchmark*; basemark*; battery bar*; battery limiter*; batterybar*; \
            batterycare*; batteryinfoview; batterymon*; belarc advisor*; \
            blackmagic disk speed test*; blender benchmark*; burnintest*; cinebench*; \
            clocktuner*; core temp*; coretemp; corona benchmark; cpu-z*; cpuid*; crossmark*; \
            custom resolution utility*; dead pixel*; dpc latency checker*; dram calculator*; \
            easy tune*; easytune*; eizo monitor test; everest ultimate*; evga precision*; \
            fan control*; fancontrol; firestorm; furmark*; futuremark*; geekbench*; \
            geeks3d furmark*; gfxbench*; gigabyte aorus engine*; gigabyte app center*; \
            gigabyte control center*; gpu tweak*; gpu-z; hci memtest*; hd tach*; \
            heaven benchmark*; hwbot*; hwinfo*; hwinfo32*; hwinfo64*; hwmonitor*; \
            injuredpixels*; intel burn test*; intel extreme tuning utility*; intel xtu*; \
            intel(r) extreme tuning utility*; intelburntest*; iometer*; karhu*; keyboardtest*; \
            latencymon*; libre hardware monitor*; librehardwaremonitor; maxon cinebench*; \
            memtest*; memtest86*; moninfo; monitor asset manager; monitortest*; \
            msi afterburner*; msi kombustor*; novabench*; occt*; open hardware monitor*; \
            openhardwaremonitor; palit thundermaster*; passmark*; pcmark*; performancetest*; \
            powermax*; precision x1*; prime95*; ram test; real temp*; realtemp; rgb fusion*; \
            riva tuner*; rivatuner*; ryzen controller*; ryzen dram calculator*; ryzen master*; \
            ryzenadj*; sandra; sapphire trixx*; sisoftware sandra*; siv*; siw*; speccy*; \
            speedfan*; super pi*; superpi*; superposition benchmark*; system information; \
            system information for windows; techpowerup*; testmem5*; throttlestop*; \
            thundermaster; tm5; trixx; ul benchmarks; unigine*; userbenchmark*; \
            v-ray benchmark*; valley benchmark*; vrmark*; xtreme tuner*; y-cruncher*; \
            zentimings*; zotac firestorm*",
    ids: &[],
    programs: &["mdsched.exe", "msinfo32.exe"],
};

pub(super) const DRIVERS: Known = Known {
    heading: "Drivers and updates",
    names: "acer*; ai suite*; alienware*; amd catalyst*; amd cleanup utility; \
            amd install manager; amd radeon software*; amd software*; appget; \
            apple software update*; armoury crate*; asus*; aura sync*; avast driver updater*; \
            avg driver updater*; awcc; bit driver updater*; care center; \
            catalyst control center; chocolatey gui*; commercial vantage*; ddu; dell*; \
            device doctor*; display driver uninstaller*; displaywidget*; double driver*; \
            dragon center*; driver booster*; driver easy*; driver fusion*; driver genius*; \
            driver talent*; driver updater*; driver verifier*; driverbackup*; drivereasy*; \
            drivermax*; driverpack*; dynabook*; file hippo app manager; fujitsu*; \
            geforce experience*; heimdal*; honor pc manager*; hp*; huawei pc manager*; intel*; \
            iobit driver booster*; kc softwares sumo*; legion; legion toolkit*; lenovo*; \
            lg control center; lg update*; media creation tool*; mi pc manager; msi*; my dell; \
            myasus*; mydell; mystic light*; ninite*; nitrosense*; nvcleanstall*; nvidia*; \
            patch my pc*; predator sense*; predatorsense*; radeon settings*; radeon software*; \
            samsung; samsung account*; samsung device care*; samsung magician*; \
            samsung recovery*; samsung settings*; samsung update*; scoop; scoop installer; sdio; \
            snappy driver installer*; softwareupdater*; sumo; supportassist*; surface; \
            surface app; toshiba*; ucheck*; unigetui*; vaio*; wau; windows 10 update assistant*; \
            windows 11 installation assistant*; windows update assistant*; \
            windows update blocker*; windows update minitool*; winget*; wingetui*; wub; wumgr",
    ids: &[
        "advancedmicrodevicesinc-*",
        "appup.intelgraphicsexperience_*",
        "microsoft.surfaceappproxy_*",
        "microsoft.surfacehub_*",
        "nvidiacorp.nvidiacontrolpanel_*",
    ],
    programs: &[],
};

pub(super) const DEVICES: Known = Known {
    heading: "Keyboards, mice, and lighting",
    names: "3dconnexion*; 3dxviewer; 3dxware*; 8bitdo*; a4tech*; akko*; asetek simsport*; \
            astro command center*; audeze*; aurora; ballistix mod utility*; beam eye tracker*; \
            bose updater*; cam; capsicain; cherry keys*; cherry utility*; cooler master*; \
            coolermaster*; corsair*; das keyboard*; deepcool*; drunkdeer*; ducky; edifier*; \
            ek-connect*; ekwb*; endgame gear*; epomaker*; epos*; evoluent*; facetracknoir*; \
            fanalab*; fanatec*; finalmouse*; flydigi*; fury ctrl*; g-wolves*; g.skill*; \
            gamecontroller*; gamesir*; gesturesign*; glorious; glorious core*; glorious model*; \
            govee*; gulikit*; headsetcontrol*; hue sync*; hyperx*; icue*; inzone hub*; jabra*; \
            jackrgb; jbl*; kanata*; karabiner*; kensington*; kensingtonworks*; keychron*; \
            keymanager; keymapp; keytweak*; kingston fury ctrl*; kmonad*; l-connect*; lamzu*; \
            lian li*; lifx*; logi*; logitech*; loupedeck*; mad catz*; masterctrl*; masterplus*; \
            microsoft accessory center*; microsoft mouse and keyboard center*; \
            monogram creator*; monsgeek*; mouse and keyboard center; \
            mouse and keyboard settings; moza*; nacon*; nanoleaf*; ngenuity*; ninjutso*; nzxt*; \
            omen audio control*; openrgb*; opentrack*; palette gear*; patriot viper*; phanteks*; \
            philips hue sync; pit house; plantronics*; poly lens*; precision touchpad*; \
            project aurora*; pulsar fusion*; qmk configurator*; qmk msys*; qmk toolbox*; \
            quantumengine*; racehub; razer*; redragon*; rgb sync*; rk; roccat*; royal kludge*; \
            scuf*; sennheiser*; setpoint*; sharpkeys*; signalrgb*; simapp pro; simapppro; \
            simhub*; simucube*; sony inzone*; spacemouse*; steelseries*; strokeit*; \
            strokesplus*; surface dial*; swarm ii; swiftpoint*; synaptics*; t.a.r.g.e.t*; \
            team t-force*; thermaltake*; thrustmaster*; tobii*; touchcursor*; touchpad*; \
            tourbox*; trackballworks*; trackir*; trident z lighting control*; true drive*; \
            tt rgb plus*; turtle beach*; varmilo*; vaxee*; via; via-desktop; vial; victrix*; \
            virpil*; vkb*; vkbdevcfg*; vpc configuration*; whirlwindfx*; winwing*; wled*; \
            wootility*; wooting*; x-mouse button control*; xencelabs*; xmousebuttoncontrol; \
            xpg prime*; yeelight*; zowie*; zsa*",
    ids: &[],
    programs: &[],
};

pub(super) const DESKTOP: Known = Known {
    heading: "Desktop customization",
    names: "7+ taskbar tweaker*; 8gadgetpack*; accentapplicator; acrylic everywhere; \
            actual multiple monitors*; actual title buttons*; actual window manager*; \
            alt-tab terminator*; altdrag*; altsnap*; always on top*; aquasnap*; artpaper; \
            artpip*; audioflyout*; auto dark mode*; autodarkmode*; autohidedesktopicons*; \
            autohidemousecursor*; backgroundswitcher; battery flyout*; betterdesktoptool*; \
            betterdiscord*; bewidgets; bing wallpaper*; bongo cat*; bongocat*; bug.n; \
            ccontextmenu; circle dock*; classic explorer settings; classic shell*; \
            classic start menu*; clickmonitorddc*; clock widget*; context menu manager*; \
            contextmenumanager; coodesker*; cursor changer; cursorfx*; custom cursor*; \
            customizer god; deskpins*; deskscapes*; desktop gadgets*; desktop goose; \
            desktop mate; desktopok*; desktoprestore*; dexpot*; displayfusion*; \
            displaymagician*; divvy*; dual monitor taskbar*; dual monitor tools*; dwm-win32; \
            dwmblurglass; dynamic island*; dynamic theme*; dynamicwin; easy context menu*; \
            electric sheep*; eleven clock; elevenclock*; explorerpatcher*; falconx; fancywm*; \
            fancyzones; fences; fliqlo; fluentflyout*; folder marker*; folder painter*; \
            foldericon*; foldico*; gadgets revived*; geektool; glazewm*; hide desktop icons; \
            iconpackager*; iconrestorer*; iobit start menu 8*; john's background switcher*; \
            komokana; komorebi*; launchpad; little big mouse; littlebigmouse*; \
            lively wallpaper*; maxto*; mediaflyout; mica for everyone*; micaforeveryone; \
            microsoft bing wallpaper*; microsoft powertoys*; modernflyouts*; \
            monitor profile switcher; monitorian; mosaico*; mouse unsnag; multiplicity; muzei; \
            mydockfinder*; nexus dock; nilesoft shell*; nimi*; object desktop*; objectdesktop*; \
            objectdock*; oldnewexplorer*; open shell menu settings; open-shell*; plasmoid; \
            plastuer*; plinth; powertoys*; push video wallpaper*; rainbow folders*; \
            rainfolders*; rainmeter*; realworld cursor editor*; realworld icon editor*; reicon*; \
            right click enhancer*; rk launcher*; rocketdock*; roundedtb*; samurize*; \
            screensaver*; secureuxtheme*; seelen ui*; seelen-ui; shellexview; shellmenuview; \
            shimeji*; soundpackager*; spicetify*; stardock*; start menu reviver*; start menu x*; \
            start10*; start11*; start8*; startallback*; startisback*; startisgone; sucrose*; \
            switcheroo*; sylphyhorn*; t-clock*; taskbar groups*; taskbar tweaker; taskbarx*; \
            themetool; topmost; translucent tb; translucenttb*; twinkle tray*; \
            ultimate windows tweaker*; ultramon*; ultrauxthemepatcher*; unsplash wallpapers*; \
            uxtheme*; virtual space; virtuawin*; vistaswitcher*; vpet*; wallcat; wallhaven*; \
            wallpaper engine*; wallpaper hub; widget launcher*; widgetlauncher; widgets hd; \
            winaero*; windhawk*; window on top; windowblinds*; windowgrid*; \
            windows auto night mode*; windowspacegrid; windowtop*; windynamicdesktop*; winflip; \
            winlaunch*; winstep nexus*; winstep xtreme*; winxcorners*; workspacer*; xwidget*; \
            yasb*; zebar*",
    ids: &["40459file-new-project.eartrumpet_*", "microsoft.powertoys*"],
    programs: &[],
};

pub(super) const LAUNCHER: Known = Known {
    heading: "Launchers and search",
    names: "8start; 8start launcher*; agent ransack*; alfred; altrun*; anytxt*; appetizer; \
            astrogrep*; asuite; baregrep*; bing; cerebro*; command palette; copernic*; dngrep*; \
            docfetcher*; effective file search; everything; everything (x64); \
            everything toolbar; everythingtoolbar; executor; farr; filelocator lite*; \
            filelocator pro*; filesearchex*; find and run robot; findandrunrobot*; \
            flow launcher*; fluent search*; fsearch; glarysoft quick search; google; google app; \
            google app for desktop; google search; grepwin*; jetsearch; keypirinha*; launchbar*; \
            launchy*; liberkey*; listary*; lookeen*; lupo pensuite; maye*; mobalaunch; \
            mythicsoft*; plaunch; portableapps.com*; powertoys run; pstart; puggle; \
            quick launch*; quick search; quicker; quicksilver; raycast*; recoll*; rolan; rubick; \
            run; search; searchmyfiles; seekfast*; sideswipe; slickrun*; start portableapps.com; \
            superfinder*; symenu*; tidytabs*; true launch bar*; ueli*; ulauncher; \
            ultrafilesearch*; ultrasearch*; utools*; windows grep*; windows search; wingrep; \
            wise jetsearch*; wox*; x1; x1 search*; zazu; zerolaunch*",
    ids: &[
        "microsoft.bingsearch_*",
        "microsoft.commandpalette_*",
        "microsoft.windows.shell.rundialog",
    ],
    programs: &[],
};

pub(super) const AUTOMATION: Known = Known {
    heading: "Automation and clipboard",
    names: "1clipboard; actiona; activewords*; advanced task scheduler*; ahk*; \
            airdroid personal; airytec switch off; amp winoff; arsclip*; atext; auto clicker*; \
            auto mouse clicker*; auto shutdown*; autoclicker*; autohotkey*; automagic; \
            automation anywhere*; autotext; axiom.ai*; bardeen; beeftext*; beetroot; \
            bettertouchtool; blue prism*; breevy*; clcl; clipangel*; clipboard history; \
            clipboard magic; clipboard manager*; clipboard master*; clipboardfusion*; clipclip*; \
            clipdiary*; clipmate*; cliptory; clipx; comfort clipboard*; copyq*; ditto; \
            ditto clipboard*; don't sleep*; ecopaste; espanso*; event ghost; eventghost*; \
            fastfox*; flashpaste*; gs auto clicker*; huginn; ifttt; instanttext*; intel unison*; \
            jitbit macro recorder*; jitouch; kde connect*; keyboard maestro; keystarter*; \
            macro creator*; macro express*; macro recorder*; macro scheduler*; macrorecorder*; \
            make.com; microsoft power automate*; mini mouse macro*; mobile mouse*; \
            mouse jiggler*; mouse recorder*; mouse server*; move mouse*; n8n*; node-red*; \
            nodered; op auto clicker*; opautoclicker*; openrpa*; pastebar*; pasteboard; \
            pastepal; phrase express*; phraseexpress*; power automate*; poweroff*; \
            pulover's macro creator*; push to run; quickclipboard; quickkeys; quicktext*; \
            remembr; remote mouse*; robocorp*; robointern*; robotask*; rpa framework; \
            shortkeys*; shutdown timer*; shutter; sikuli*; sikulix*; simple shutdown timer; \
            splinterware*; stay awake; strokesplus.net*; switch off; system scheduler*; \
            task scheduler; tasker; taskt*; text blaze; texter; textexpander*; tinytask*; \
            triggercmd*; ui.vision*; uipath*; unified remote*; visualcron*; wifi mouse*; \
            winautomation*; window spy; wise auto shutdown*; z-cron*; zapier",
    ids: &["microsoft.powerautomatedesktop_*"],
    programs: &["taskschd.msc"],
};

pub(super) const BOOT: Known = Known {
    heading: "USB drives and disc images",
    names: "alcohol 120%*; android usb*; anytoiso*; aomei pe builder*; balenaetcher*; bootice; \
            check flash; chipgenius*; daemon tools*; deepin boot maker*; dism gui*; dism++*; \
            easy2boot*; easybcd*; easyuefi*; elaborate bytes*; etchdroid; etcher; fakeflashtest; \
            fat32 format*; fat32format; fedora media writer*; flexihub*; folder2iso*; \
            gizmo drive; grub2win*; guiformat*; h2testw; hdd low level format tool*; \
            hdd raw copy tool*; hiren's bootcd*; hirens*; hp usb disk storage format tool*; \
            imageusb*; iso workshop*; isodisk*; isoworkshop*; magiciso*; media creation tool*; \
            medicat*; msmg*; multibootusb*; nlite*; ntlite*; oscdimg; osf mount; osfmount*; \
            pebakery*; phantom drive; popsicle; poweriso*; raspberry pi imager*; refind*; \
            rmprepusb*; rosa image writer; rt se7en lite*; rufus*; sardu*; sd card formatter*; \
            sd memory card formatter*; sdformatter*; startup disk creator; \
            suse studio imagewriter; ultraiso*; unetbootin*; universal usb installer*; \
            usb disk ejector*; usb drive letter manager; usb image tool*; usb network gate*; \
            usb oblivion; usb over network*; usb safely remove*; usbdeview*; usbdlm*; \
            usbimager*; usbip*; uup dump*; ventoy*; ventoy2disk; virtual clonedrive*; \
            virtualhere*; vlite*; win32 disk imager*; win32diskimager; winbuilder*; wincdemu*; \
            windows 7 usb/dvd download tool*; windows usb/dvd download tool*; winiso*; \
            winntsetup*; winreducer*; winsetupfromusb*; wintobootic*; wintousb*; woeusb*; xboot; \
            yumi*; zentimo*",
    ids: &[],
    programs: &[],
};

pub(super) const NETWORK: Known = Known {
    heading: "Network tools",
    names: "acrylic wi-fi*; acrylic wifi*; advanced hostmonitor*; advanced ip scanner*; \
            advanced port scanner*; angry ip scanner*; aquiladns; aruba*; asus router; asuswrt*; \
            baidu wifi hotspot; best trace; besttrace*; bind*; bitmeter*; capsa*; cfos*; \
            cfosspeed*; chanalyzer*; cisco asdm*; cisco configuration professional*; \
            cisco network assistant*; cisco packet tracer*; cloudflare ddns; colasoft*; \
            connectify*; cports; currports*; d-link*; ddns updater; ddns-go; depicus*; devolo*; \
            dns benchmark*; dns jumper*; dnsbench*; dnsdataview; dnsjumper; dnsquerysniffer; \
            du meter*; dynu*; ekahau*; emco ping*; eve-ng*; fast.com; fing*; fritz!*; \
            fritz!box*; gns3*; heatmapper*; hercules setup utility*; homedale*; hostmonitor*; \
            inadyn; inssider*; ip calculator*; ip changer*; ip switcher*; ipconfig*; iperf*; \
            iscsi initiator; jperf*; lan speed test*; lanspeedtest*; lansweeper*; librenms; \
            librespeed*; linksys*; mac address changer*; manageengine*; maryfi*; masscan*; \
            meraki*; metageek*; mhotspot*; microsoft network speed test; mikrotik*; \
            mobile hotspot; multiping*; my publicwifi*; mydlink; mypublicwifi*; nagios*; \
            namebench*; ncat*; net speed monitor*; netbalancer*; netcat*; netcut*; netgear*; \
            netscan*; netsetman*; netspeedmonitor*; netspeedtray; netspot*; nettest*; \
            nettraffic*; network scanner*; network speed test; networkmanager; networx*; \
            nexttrace*; nighthawk*; nmap*; no-ip duc*; no-ip dynamic*; nperf*; observium; \
            omada*; ookla speedtest*; open visual traceroute*; opentrace*; opmanager*; \
            ostinato*; ostoto*; packet sender*; packet tracer*; packetsender; ping plotter*; \
            pingcastle*; pingplotter*; pingtools*; port forward network utilities*; \
            portforward*; portqryui; powerline*; prtg*; quicksetdns; ruckus*; servers alive*; \
            simple ip config*; smac*; socat*; sockettest*; softperfect*; sokit; solarwinds*; \
            speedtest*; spiceworks*; subnet calculator*; synology router; tamograph*; \
            tcp optimizer*; tcp/ip manager*; tcpoptimizer; technitium*; tessabyte*; the dude*; \
            tmac*; tp-link*; tplink*; tracert*; trafficmonitor*; ubiquiti*; unifi*; upnp*; \
            uptime kuma; virtual router*; vistumbler*; visual traceroute*; vmping*; \
            wake on lan*; wakemeonlan*; whatsup gold*; who is on my wifi*; wi-fi scanner*; \
            wifi analyzer*; wifi explorer*; wifi scanner*; wifiinfoview; wifiman*; winbox*; \
            winmtr*; wireless network watcher; wirelesskeyview; wireshark*; wnetwatcher; wol*; \
            xirrus*; yogadns*; zabbix*; zenmap*",
    ids: &[],
    programs: &["iscsicpl.exe"],
};

pub(super) const WINDOWS: Known = Known {
    heading: "Windows tools",
    names: "active directory*; administrative tools; alwaysup*; anvir*; autorun organizer*; \
            autoruns*; bluelife hosts editor; calculator; calculator++; calculatorx; \
            character map; chris titus*; clock; component services; computer management; \
            control panel; date and time; default apps; \
            deployment and imaging tools environment; deployment tools*; deployment workbench; \
            deskcalc*; dev home; device manager; disk management; ease of access center; \
            easy service optimizer*; environment variables editor; event viewer; feedback hub; \
            firedaemon*; fixwin*; free42*; get help; get started; group policy management; \
            hosts editor*; hosts file editor*; hostsman*; hp prime*; internet options; \
            local group policy editor; local security policy; magical jelly bean keyfinder*; \
            math input panel; microsoft deployment toolkit*; microsoft store; \
            moffsoft calculator*; nssm*; numi; optimizer; path editor; patheditor*; \
            performance monitor; policy plus; policyplus; power options; \
            powertoys environment variables; print management; process explorer*; \
            process lasso*; process monitor*; produkey*; programs and features; qalculate; \
            qalculate!*; quick assist; rapid environment editor*; reg organizer*; regcool*; \
            regedit*; registrar registry manager*; registry editor; registry finder*; \
            registry workshop*; regscanner; regseeker*; remote desktop connection; \
            remote server administration tools*; resource monitor; rpn calculator*; rsat*; run; \
            server manager; servicepilot; services; servy*; settings; showkeyplus*; soulver*; \
            speech recognition; speedcrunch*; startup delayer*; startup manager*; \
            steps recorder; sticky keys; switchhosts*; sysinternals suite; system configuration; \
            system information; task explorer; task manager; taskexplorer; taskmgr++; tips; \
            tweak-10*; tweaking.com*; tweaknow*; what is hang; whatinstartup; windows adk*; \
            windows admin center*; windows administrative tools; windows app cert kit; \
            windows assessment*; windows calculator; windows easy transfer; \
            windows fax and scan; windows features; windows media player legacy; \
            windows memory diagnostic; windows repair*; windows system image manager*; \
            windows tools; windows update; winsw; wintoys*; winutil; winver; wsreset",
    ids: &[
        "microsoft.gethelp_*",
        "microsoft.getstarted_*",
        "microsoft.sysinternalssuite_*",
        "microsoft.windows.administrativetools",
        "microsoft.windows.controlpanel",
        "microsoft.windows.devhome_*",
        "microsoft.windows.shell.rundialog",
        "microsoft.windowsalarms_*",
        "microsoft.windowscalculator_*",
        "microsoft.windowsfeedbackhub_*",
        "microsoft.windowsstore_*",
        "windows.immersivecontrolpanel_*",
    ],
    programs: &[
        "charmap.exe",
        "cleanmgr.exe",
        "comexp.msc",
        "compmgmt.msc",
        "devmgmt.msc",
        "dfrgui.exe",
        "diskmgmt.msc",
        "dsa.msc",
        "eventvwr.msc",
        "gpedit.msc",
        "gpmc.msc",
        "mdsched.exe",
        "msconfig.exe",
        "msinfo32.exe",
        "optionalfeatures.exe",
        "perfmon.exe",
        "perfmon.msc",
        "printmanagement.msc",
        "psr.exe",
        "recoverydrive.exe",
        "regedit.exe",
        "resmon.exe",
        "secpol.msc",
        "servermanager.exe",
        "services.msc",
        "taskmgr.exe",
        "taskschd.msc",
    ],
};

pub(super) const ACCESSIBILITY: Known = Known {
    heading: "Accessibility",
    names: "acapela*; ava accessibility; balabolka*; be my eyes; boardmaker*; bookshare*; \
            bookworm reader; braille*; brightness slider*; brltty*; camera mouse*; cepstral*; \
            cereproc*; claroread*; clarosoftware*; click-n-type*; clicknype; color oracle*; \
            colorblind assistant*; comfort on-screen keyboard*; communicator; desktop lighter*; \
            dimscreen; dolphin guide*; dolphin screenreader*; dolphin supernova*; duxbury*; \
            dwell clicker*; enable viacam*; eviacam; eyegaze*; free virtual keyboard*; \
            freedom scientific*; google live transcribe; grid 3; guide connect*; headmouse*; \
            hot virtual keyboard*; imagnify; immersive reader; irlen*; ivona*; jaws; \
            jaws for windows*; kurzweil*; learning ally*; lightkey*; live captions; \
            livetranscribe; magical magnifier; magnifier; microsoft seeing ai; narrator; \
            naturalreader*; nonvisual desktop access*; nvda*; on-screen keyboard; openbook; \
            opendyslexic*; optikey*; otter captions; pangobright*; proloquo*; purple vrs; \
            read and write*; read&write*; seeing ai; sight savers; smylemouse*; \
            snap core first*; snap scene*; sorenson*; soundscape; speech recognition; speechify; \
            supernova; system access*; textaloud*; the grid 2; thunder screenreader*; \
            tobii communicator*; tobii dynavox*; touch keyboard; touch-it virtual keyboard*; \
            virtual magnifying glass*; visolve*; vocalizer*; voice access; voice dream reader*; \
            window-eyes*; windows speech recognition; zoomtext*",
    ids: &[],
    programs: &[
        "livecaptions.exe",
        "magnify.exe",
        "narrator.exe",
        "osk.exe",
        "voiceaccess.exe",
    ],
};

pub(super) const PHONE: Known = Known {
    heading: "Phones and tablets",
    names: "3utools*; 4ukey*; 5kplayer; airdroid*; airserver*; aiseesoft fonelab*; \
            android file transfer*; anlink*; anytrans*; apowermirror*; apple devices; \
            apple mobile device*; blackberry*; boox*; copytrans*; dr.fone*; droid explorer; \
            droid transfer*; duet; duet display*; easeus mobimover*; fitbit; fitbit connect*; \
            fonelab*; fonepaw*; galaxy; galaxy book*; galaxy buds*; galaxy connect*; \
            garmin express*; handshaker*; hisuite*; honor suite*; honorsuite; htc*; \
            huawei hisuite*; i-funbox*; i4tools*; ibackup viewer*; ibackupbot*; icloud*; \
            iexplorer*; ifunbox*; imazing*; imobie*; imyfone*; intel unison*; \
            iphone backup extractor*; itools*; itunes; kde connect*; kies*; laixi*; letsview*; \
            lg bridge*; lg mobile*; lockwiper*; lonelyscreen; luna display*; mi pc suite*; \
            mi phone assistant*; miui+; mobikin*; mobiledit*; mobiletrans*; mobimover*; \
            mobogenie*; moborobo; motorola device manager*; motorola smart connect; \
            myphoneexplorer*; nokia*; oneplus*; openmtp; oppo*; pc companion*; phone link; \
            phone mirror*; phoneclean*; phonerescue*; pushbullet phone; quick share*; reflector; \
            reiboot*; remarkable; samsung dex*; samsung flow*; samsung gallery*; samsung kies*; \
            samsung notes*; samsung phone*; samsung quick share*; samsung smart switch*; \
            smart connect*; smart switch*; sony xperia companion*; spacedesk*; \
            supernote partner; syncios*; tc games*; tcgames; tenorshare 4ukey*; \
            tenorshare reiboot*; tunesgo*; ultfone*; vivo*; wacom inkspace*; \
            wondershare dr.fone*; wondershare mobiletrans*; wootechy*; wormhole; xiaomi*; \
            xperia companion*; xperia transfer*; your phone; zte*",
    ids: &[
        "appleinc.appledevices_*",
        "appleinc.icloud_*",
        "appleinc.itunes_*",
        "microsoft.yourphone_*",
    ],
    programs: &[],
};
