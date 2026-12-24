//! Development: the names this theme's apps go by.

use super::Known;

pub(super) const CODE: Known = Known {
    heading: "Code editors",
    names: "advanced installer*; akelpad; altova*; android studio*; antigravity; \
            antigravity ide; apache netbeans*; appcode; aptana studio*; aqua; araxis merge*; \
            arduino ide*; atom; augment; autoit*; b4a; b4j; b4x*; beyond compare*; \
            blend for visual studio*; bluefish*; bluej; blumentals*; bowpad; brackets; \
            c++ builder*; c++builder*; claude code; claude code haha; clion*; clojure ide; \
            cmake*; code - oss; code compare*; code::blocks*; codeblocks*; codelite; \
            codelobster*; codeskulptor; codex; coffeecup*; crimson editor; cudatext; \
            cuis smalltalk; cursive; cursor; dash; datagrip*; dataspell*; delphi*; deltawalker*; \
            dev-c++*; devcompare*; devdocs; devin; devtoys*; diffinity; diffmerge*; diffuse; \
            dnspy; doom emacs; dotnet*; dotpeek; doxygen*; doxywizard; dr. scheme; drjava; \
            drracket; eclipse; eclipse ide*; eclipse java*; editix*; editpad*; editplus*; \
            elixir; emacs*; emacsclient; embarcadero*; emeditor*; erlang*; examdiff*; far edit; \
            fbide; flashdevelop*; fleet; fortran ide; free pascal*; freebasic*; geany; gedit; \
            gnu emacs*; goland*; greenfoot; gvim*; haxedevelop; helix; htmlpad*; idle; \
            idle (python*; inno setup*; install creator*; installshield*; intel oneapi*; \
            intellij idea*; ipython; jcreator*; jdeveloper*; jedit; jetbrains client; \
            jetbrains fleet; jetbrains gateway*; jetbrains rider*; jetbrains toolbox; jgrasp; \
            json editor*; julia; kate; kdevelop; kdiff3*; kiro; komodo; komodo edit*; \
            komodo ide*; kwrite; lapce; lazarus; lazarus ide*; leksah; light table; linqpad*; \
            liquid studio*; liquid xml*; lite xl; livecode*; matlab editor; meld; micro; \
            microsoft visual basic*; microsoft visual c++; microsoft visual studio*; \
            monodevelop; mps*; mu; mu editor; mu-editor; myeclipse*; nano; ncrunch*; neovide; \
            neovim*; netbeans*; ninja-ide; notepad; notepad next; notepad++; notepad2*; \
            notepad3; notepad4; notepadnext; notepads; notepads app; nova; nsis*; nusphere*; \
            nvim-qt; nvu; opencode; oracle jdeveloper*; oxygen; oxygen xml*; p4merge*; pearai; \
            pharo*; phoenix code; phped*; phpstorm*; positron; powergrep*; processing; \
            processing ide*; programmer's notepad*; pspad*; pulsar; purebasic*; pycharm*; \
            pyscripter*; python ide; pyzo; qt assistant*; qt creator*; qt designer*; \
            qt linguist*; racket; rad studio*; rapid css*; rapid php*; red panda c++*; \
            regexbuddy*; regexmagic*; resedit; resharper*; resource hacker; restorator*; rider; \
            rj texteditor*; roslynpad; rubberduck; rubymine*; rustrover*; scite4autoit*; \
            scratch; scratch desktop; semanticmerge*; setup factory*; sharpdevelop*; \
            simply fortran*; spacemacs; spring tool suite*; spring tools*; spyder*; squeak; \
            stylus studio*; sublime text*; swi-prolog*; textadept; textpad*; theia ide; thonny*; \
            ti code composer*; trae; twinbasic; uestudio*; ultraedit*; velocity; vim; \
            visual basic*; visual studio; visual studio code*; visual studio community*; \
            visual studio enterprise*; visual studio insiders; visual studio installer; \
            visual studio professional*; void; vscodium*; warp code; webstorm*; webuilder*; \
            windsurf; windsurf - next; winfbe; wing; wing 101*; wing personal*; wing pro*; \
            winmerge*; wix toolset*; writerside; xml notepad*; xmlspy*; xojo*; zeal; zed; \
            zend studio*",
    ids: &["microsoft.visualstudiocode*", "microsoft.windowsnotepad_*"],
    programs: &["code.exe", "devenv.exe", "notepad++.exe", "notepad.exe"],
};

pub(super) const TERMINAL: Known = Known {
    heading: "Terminals and shells",
    names: "4nt; absolutetelnet*; alacritty; almalinux*; alpine wsl; \
            anaconda powershell prompt*; anaconda prompt*; arch linux; arch wsl; archwsl; \
            attachmate*; babun; clink*; clisp; cmder; command prompt; conemu*; console2; \
            consolez; contour; coolterm*; cygwin*; cygwin64 terminal; debian*; \
            developer command prompt*; developer powershell*; distrolauncher; docklight*; \
            easywsl; elvish; extraterm*; far manager*; fedora linux*; fedora remix*; \
            fedoraremix*; fluent terminal; ghci; ghostty; git bash; git cmd; git for windows*; \
            hterm; hyper; hyperaccess*; hyperterminal*; ibm personal communications*; \
            interactive ruby*; kali linux*; kitty; mingw*; miniconda*; miniforge prompt*; \
            mintty; mobaxterm; mocha tn*; msys2*; node.js; node.js command prompt; nushell; \
            ocaml; oh my posh; opensuse*; oracle linux*; pengwin*; perl; poshgui; powergui*; \
            powershell*; putty; pwsh; python; python (command line); quick shell*; quickshell; \
            r; r i386*; r x64*; realterm*; rio; rlogin; rocky linux*; royal tsx; ruby; sbcl; \
            serial monitor; start command prompt with ruby; strawberry perl*; suse linux*; \
            tabby; take command*; tcc*; tera term*; teraterm*; terminal; terminal preview; \
            terminus; termite; termius; tn3270*; ubuntu*; warp; wave; wave terminal; waveterm; \
            wezterm; windows powershell*; windows subsystem for linux*; windows terminal*; \
            windows-terminal quake; wsl; wsl manager; wsl settings; wsl ui; \
            x64 native tools command prompt*; x64_x86 cross tools command prompt*; \
            x86 native tools command prompt*; x86_x64 cross tools command prompt*; xonsh; yat; \
            zellij*; zoc*",
    ids: &[
        "microsoft.powershell*",
        "microsoft.windowsterminal*",
        "microsoft.wsl",
        r"{1ac14e77-02e7-4e5d-b744-2eb1ae5198b7}\cmd.exe",
    ],
    programs: &["powershell.exe", "powershell_ise.exe", "pwsh.exe", "wt.exe"],
};

pub(super) const GIT: Known = Known {
    heading: "Git and version control",
    names: "anchorpoint*; aurees; azure devops*; bitbucket; codeberg; desktop plus; forgejo; \
            fork; gerrit; gh dash; git; git cola; git extensions*; git gui; git tower; git-cola; \
            gitahead; gitblade; gitbutler; gitea*; gitextensions; gitfiend; gitg; github; \
            github desktop*; gitify; gitk; gitkraken*; gitlab; gitlens; gitnuro; gittyup; gitup; \
            gmaster; gogs; graphite.dev; helix core*; helix visual client*; jujutsu; lazygit; \
            mercurial*; p4admin; p4v; perforce*; pijul; plastic scm*; rapidsvn; relagit; \
            slik subversion*; smartgit*; sourcegear*; sourcegit; sourcetree*; sublime merge*; \
            subversion*; svn; syncro svn*; tortoise; tortoisecvs*; tortoisegit*; tortoisehg*; \
            tortoisesvn*; tower; ungit; unity devops version control*; unity version control*; \
            visualsvn*; working copy",
    ids: &[],
    programs: &[],
};

pub(super) const DATABASE: Known = Known {
    heading: "Databases",
    names: "adminer; airtable; another redis desktop manager; antares sql; apexsql*; \
            application stack builder; aqua data studio*; arangodb*; azure data studio*; \
            baserow; beekeeper studio*; cassandra*; chartdb; clickhouse*; couchbase*; \
            database.net*; datagrip*; db browser (sqlcipher); db browser (sqlite); \
            db browser for sqlite*; db designer*; db optimizer*; db2*; dbartisan*; dbbeaver; \
            dbdiagram; dbeaver*; dbforge*; dbgate*; dbkoda; dbschema*; dbvisualizer*; drawsql; \
            duckdb*; elasticvue; er/studio*; erwin*; firebase; firebird*; flamerobin*; \
            flyspeed sql*; h2 console; hackolade*; heidisql; hsqldb*; ibconsole; ibexpert*; \
            ibm data studio*; idera*; import and export data*; influxdb*; interbase*; kibana; \
            luna modeler; mariadb*; mdb plus; mdb viewer*; mdbplus; medis; \
            microsoft azure data studio; microsoft sql server management studio*; mongobooster; \
            mongodb compass*; mongodbcompass; moon modeler; mysql*; navicat*; neo4j*; nocodb; \
            nosql booster*; nosqlbooster*; odbc data sources*; oracle sql developer*; outerbase; \
            pgadmin*; phpmyadmin; pl/sql developer*; planetscale; postbird; postgresql*; \
            postico; psql; quickredis; rapidsql*; razorsql; redgate*; redis desktop manager; \
            redis insight*; redisinsight*; resp.app; robo 3t*; robomongo; sap hana studio*; \
            sql compare*; sql complete*; sql developer; sql prompt*; sql server; \
            sql server configuration manager*; sql server import*; \
            sql server management studio*; sql server profiler*; sql shell (psql); \
            sql toolbelt*; sql workbench*; sqldbm; sqldeveloper; sqlectron*; sqlite browser; \
            sqlite expert*; sqlitespy; sqlitestudio*; sqlpro*; sqltools; sqlyog*; squirrel sql*; \
            ssms; stackbuilder; studio 3t*; supabase; surrealdb*; surrealist; tableplus; \
            tableplus alpha; tiny rdm; toad*; valentina studio*; vertabelo",
    ids: &[],
    programs: &["odbcad32.exe", "ssms.exe"],
};

pub(super) const WEB: Known = Known {
    heading: "API and web tools",
    names: "advanced http client; advanced rest client*; altair; apache; apache http server*; \
            apache netbeans*; apache tomcat*; apidog*; apifox*; apipost; apollo studio; \
            banana cake pop*; bloomrpc; browsersync; bruno; burp suite*; caido; charles; \
            charles proxy*; cloudflare; cloudflared; codekit; configure tomcat; cpanel; cypress; \
            deno; devkinsta; digitalocean; easyphp*; fiddler*; gatling*; graphiql*; \
            graphql playground; grpcui; heroku; hoppscotch*; http debugger*; http toolkit; \
            httpdebugger*; httpie*; iis*; insomnia; internet information services*; invoker; \
            jmeter*; jwt debugger; k6 studio*; katalon*; kreya; laragon*; laravel herd; \
            lighthouse; live server; loadrunner*; local by flywheel; localtunnel; localwp; \
            mailhog; mailpit; mamp*; mitmproxy*; mitmweb; monitor apache servers; \
            monitor tomcat; mqtt explorer; mqtt.fx; mqttbox; mqttx*; namecheap; netdata; \
            netlify; nginx*; ngrok*; nightingale rest client; nitro graphql; nvm for windows; \
            owasp zap*; papercut; papercut smtp; phpdesktop; playwright*; plesk*; polypane; \
            postman*; prepros*; proxyman*; ranorex*; rapidapi*; readyapi*; reqable*; requestly*; \
            responsively; responsively app; restfox; restlet client; scout-app; screaming frog*; \
            selenium ide*; sitebulb*; sizzy; smtp4dev; soapui*; start wampserver; stoplight*; \
            studio by wordpress.com; swagger*; talend api tester; telerik fiddler*; \
            telerik test studio*; testcafe studio; testcomplete*; thunder client; tinkerwell; \
            tomcat*; uniform server*; uwamp; vercel; volta; wampserver*; wampserver64; \
            websocket king; wordpress desktop; wordpress studio; xampp*; xenu's link sleuth; \
            yaak; zed attack proxy*",
    ids: &["microsoft.fiddler*"],
    programs: &[],
};

pub(super) const CONTAINER: Known = Known {
    heading: "Containers and virtual machines",
    names: "aptakube; aws; aws cli*; aws sam*; aws toolkit*; aws tools*; azure; azure cli*; \
            azure cosmos db emulator*; azure kubernetes*; azure storage explorer*; bluestacks x; \
            bochs*; cameyo*; citrix xencenter*; cloud tools for powershell; colima; containerd; \
            devpod; docker*; dockstation; freelens; gnome boxes; google cloud sdk*; \
            google cloud tools*; headlamp; hyper-v*; k0s; k9s; kitematic*; kubenav; kubernetic; \
            lazydocker; lens; lens desktop; localstack*; microsoft azure*; minikube*; monokle*; \
            multipass*; nutanix*; octant; okteto; openlens; oracle virtualbox*; \
            oracle vm virtualbox*; orbstack; parallels*; podman*; portainer*; portworx*; \
            proxmox*; pulumi*; pve-*; qemu*; rancher desktop*; remote viewer; sandboxie*; \
            seabird; shade sandbox; skaffold; terraform*; testcontainers desktop; thinapp*; \
            turbo.net; utm; vagrant*; virt-manager; virt-viewer*; virtual network editor; \
            virtual pc*; virtualbox*; virtviewer; vmconnect; vmware converter*; vmware fusion*; \
            vmware player*; vmware vcenter*; vmware vsphere*; vmware workstation*; \
            vsphere client*; windows admin center; windows sandbox; windows virtual pc*; \
            windows xp mode; xcp-ng center*; xencenter*",
    ids: &[],
    programs: &[
        "virtmgmt.msc",
        "virtualbox.exe",
        "vmplayer.exe",
        "vmware.exe",
        "windowssandbox.exe",
    ],
};

pub(super) const GAME_DEV: Known = Known {
    heading: "Game development",
    names: "adrift; adventure game studio*; agk studio*; ags editor*; appgamekit*; arcweave; \
            armory; armory3d*; articy*; aseprite*; assetripper*; assetstudio*; audiokinetic*; \
            babylon.js editor; bfxr; bitsy; buildbox*; castle game engine*; chiptone; \
            clickteam*; cocos*; cocosdashboard; cocosstudio; codecks; construct; construct 2*; \
            construct 3*; core creator; core launcher; cryengine*; defold*; dialogue designer; \
            doom builder*; flax; flax editor; flax engine; fmod*; fmodel; fps creator*; \
            free texture packer; game builder garage; game editor; gameguru*; gamemaker*; \
            gamesalad*; gb studio; gbstudio; gdevelop*; godot*; graphics frame analyzer*; \
            gtkradiant*; gzdoom builder*; hacknplan; hammer; hammer world editor; inform; \
            inform 7*; ink; inklewriter; intel gpa*; intel graphics performance analyzers*; \
            j.a.c.k.*; jsfxr; kodu game lab*; labchirp; laigter; ldtk*; leadwerks*; love2d; \
            lumberyard; löve; machinations; mgcb editor*; microsoft pix*; monogame*; \
            multimedia fusion*; naninovel; neoaxis*; netradiant*; nintendo dev interface; \
            nsight graphics*; nvidia nsight*; o3de*; ogmo editor*; ogre; ogre3d; \
            open 3d engine*; panda3d*; physicseditor*; pico-8; picotron; pix; pix on windows; \
            pixel game maker*; playcanvas; playdate simulator*; project spark; pulp; pygame*; \
            quest 3d; quickbms*; radeon developer*; radeon gpu profiler*; ren'py*; renderdoc*; \
            renpy*; rfxgen; roblox studio*; rpg developer bakin*; rpg in a box*; rpg maker*; \
            rpgmaker*; sfxr*; shoebox; slade; slade 3; smile game builder*; sprite lamp; \
            spriteilluminator*; spritestack*; sprytile; steampipe*; steamworks sdk*; stencyl*; \
            stride; stride game studio; stride launcher; tads*; texturepacker*; \
            the games factory*; tic-80; tiled; tiled map editor*; tilemap studio; tilesetter*; \
            torque; torque 2d; torque 3d; trenchbroom*; twine; twine 2*; twinmotion; \
            tyranobuilder*; uabea*; ultimate doom builder*; umodel; unity; unity hub; \
            unreal editor*; unreal engine*; upbge*; valve hammer*; visual novel maker*; \
            wolf rpg editor*; wwise*; yarn spinner*",
    ids: &[],
    programs: &[],
};

pub(super) const MOBILE: Known = Known {
    heading: "Mobile development",
    names: "3utools*; adalo; adb*; ai2 starter; aistarter; altserver; altstore; \
            android device monitor; android file transfer*; android sdk*; android studio*; \
            android virtual device*; apk easy tool; apk editor studio; apk studio; apktool*; \
            app inventor*; app store connect; appium*; bytecode viewer; capacitor; checkra1n*; \
            cydia impactor; dart devtools; deveco studio*; devicelab; draftbit; expo; expo go; \
            expo orbit; firebase console; fitbit simulator; flipper; flutter*; flutterflow*; \
            frida*; garmin connect iq*; heimdall; huawei deveco*; ionic*; jadx*; jd-gui; jeb; \
            kodular*; mi flash*; miflash*; minimal adb and fastboot*; nativescript*; odin; \
            odin3*; playdate sdk; qfil*; qpst*; qtscrcpy; react native debugger; \
            react native devtools; reactotron*; samsung odin*; scene builder; scrcpy*; \
            sideloadly*; sidestore*; sp flash tool*; testflight; thunkable; tizen studio*; \
            uad-ng; uiautomatorviewer; universal android debloater*; vysor*; webos studio*; \
            webos tv sdk*; wechat devtools; wechatdevtools; windows subsystem for android*; \
            wsa pacman*; wsa toolbox*; wsatools*; xamarin*; xcode",
    ids: &[],
    programs: &[],
};

pub(super) const DATA: Known = Known {
    heading: "Data science",
    names: "aimms*; altair ai studio*; alteryx*; ampl*; anaconda*; anylogic*; atlas.ti*; colab; \
            copasi*; cplex*; csv editor*; csved*; cvat; cytoscape*; dataiku*; datawrapper; \
            deepnote; easymorph*; eviews*; flourish; gams*; gauss; gephi*; gnu octave*; \
            gnuplot*; golden software*; google colab; google refine; grafana*; grapher; \
            graphia*; graphpad*; gretl*; gurobi*; ibm ilog*; ibm spss*; igor pro*; jamovi*; \
            jasp*; jmp*; julia; julia repl; jupyter*; jupyterlab*; kaggle; kaleidagraph*; \
            knime*; label studio*; labelimg*; labelme*; labplot*; lindo*; lingo; livebook*; \
            makesense; maple; maplesoft*; marimo; mathcad*; mathematica*; matlab*; maxima*; \
            maxqda*; miniconda*; miniforge*; minitab*; minizinc*; modern csv; moderncsv*; \
            mupad*; netlogo*; netron*; nteract*; nvidia digits*; nvivo*; observable; octave; \
            openbugs*; openrefine*; orange; orange data mining*; origin; originlab*; originpro*; \
            positron; power bi desktop*; pspp*; psppire; ptc mathcad*; qtiplot*; quirkos*; \
            r commander; rapidminer*; redash; rkward; roboflow*; ron's editor*; rons csv*; \
            rstudio*; sage math; sagemath*; sas; sas enterprise guide*; sas enterprise miner*; \
            sas studio*; scidavis*; scilab*; sigmaplot*; simulink*; smath studio*; spss*; \
            spyder*; stata*; statamp*; statase*; statistica*; stella*; superset; systat*; \
            tableau*; tablecruncher; tad; taguette*; tensorboard; trifacta*; vensim*; veusz*; \
            visidata; wandb; weka*; winbugs*; wolfram*; wxmaxima*",
    ids: &[],
    programs: &[],
};

pub(super) const ELECTRONICS: Known = Known {
    heading: "Electronics",
    names: "altium*; analog devices ltspice*; analog discovery*; arduino*; atmel studio*; \
            autodesk eagle*; automationdirect*; avr studio*; balenaetcher; betaflight*; blheli*; \
            blhelisuite*; cadence pcb*; cadsoft eagle*; cam350*; ccs; circuit simulator; \
            circuitlab; circuitmaker*; circuitstudio*; click programming*; \
            code composer studio*; codesys*; codewarrior*; connected components workbench*; \
            cs+*; cx-one*; cx-programmer*; designspark pcb*; digilent waveforms*; diptrace*; \
            e2 studio*; eagle; easyeda*; ecostruxure*; edgetx*; eeschema*; efinity*; \
            esc-configurator; esp flash download tool*; esp-idf*; esphome*; espressif*; \
            esptool*; ev3 classroom*; everycircuit*; expresslrs*; factory i/o*; factorytalk*; \
            falstad*; flatcam*; fluidsim*; footprint editor; fritzing*; gc-prevue*; geda*; \
            gerber viewer; gerblogix*; gerbv; gowin*; gtkwave*; gx developer*; gx works*; \
            horizon eda; iar*; icecube2*; inav*; intel quartus*; j-flash*; j-link*; keil*; \
            keysight*; kicad*; kinetis design studio*; klipper*; labview*; labwindows*; \
            lattice diamond*; lattice radiant*; lceda*; lego education spike*; lego mindstorms*; \
            librepcb*; logic 2; logisim*; logo! soft comfort*; logosoft*; ltspice*; mainsail; \
            makecode*; marlin*; mblock*; mcuxpresso*; micro-cap*; microchip studio*; \
            micropython*; microsoft makecode*; mission planner*; missionplanner; modelsim*; \
            modustoolbox*; mplab*; mu editor; multisim*; ngspice*; ni labview*; ni max*; \
            ni multisim*; ni package manager*; ni ultiboard*; nrf connect*; odrive tool*; \
            openocd*; openscope*; opentx companion*; orcad*; pcb calculator; pcb editor*; \
            pcb toolkit; pcbnew*; pi imager; picoscope*; platformio*; plecs*; \
            productivity suite*; proteus*; psim*; psoc creator*; pspice*; pulseview*; \
            qgroundcontrol*; quartus*; qucs*; qucsstudio*; questa*; questasim*; radiomaster*; \
            raspberry pi*; renesas flash programmer*; rigol*; rpi-imager; rslogix*; \
            s32 design studio*; saleae*; saturn pcb toolkit*; schematic editor; scratch; \
            segger*; serial studio; serialplot; siemens tia*; siglent*; sigrok*; simatic*; \
            simetrix*; simplicity studio*; somachine*; step 7*; stm32 st-link utility*; \
            stm32cube*; stm32cubeide*; stm32cubemonitor*; stm32cubemx*; stm32cubeprogrammer*; \
            studio 5000*; sysmac studio*; tasmota*; tasmotizer*; tektronix*; thonny*; \
            tia portal*; tina-ti*; tinkercad circuits; totally integrated automation*; twincat*; \
            ultiboard*; ultrascope*; ultrasigma*; uniflash*; unity pro*; vesc tool*; viewmate*; \
            vitis*; vivado*; waveforms; xilinx*; xpedition*",
    ids: &[],
    programs: &[],
};

pub(super) const DEBUGGING: Known = Known {
    heading: "Debugging and analysis",
    names: ".net reflector*; 010 editor*; accessdata ftk*; accessibility insights*; amd uprof*; \
            angr*; api monitor*; appcrashview*; application verifier*; autopsy*; autoruns; \
            baretail*; binary ninja*; blue screen view; bluescreenview*; bugsnag; busdog; \
            cff explorer*; cheat engine; cloudshark*; cmemory; cmtrace*; crash reporter; cutter; \
            cyberchef; dbgview; de4dot*; debug diag*; debugdiag*; debugview*; dependencies; \
            dependenciesgui; dependency walker; detect it easy*; device monitoring studio*; \
            dnspy*; dnspyex; dotcover*; dotmemory*; dotpeek*; dottrace*; encase*; exeinfo pe*; \
            free serial port monitor*; frhed; frida gui*; ftk imager*; ghidra*; ghidrarun; \
            global flags*; glogg*; gpuview; hex editor neo*; hex workshop*; hexed*; hexinator*; \
            hhd*; hiew*; hopper; hopper disassembler*; hxd; hxd hex editor; ida*; ilspy*; \
            imhex*; immunity debugger*; intel advisor*; intel inspector*; intel vtune*; \
            jetbrains dotpeek*; jetbrains dottrace*; justdecompile*; kaitai*; kernel debugger*; \
            klogg*; lnav; log parser studio; logexpert*; logviewplus*; lordpe; magnet axiom*; \
            malcat*; microsoft message analyzer*; microsoft network monitor*; nettools; \
            nirlauncher*; nirsoft*; npcap*; okteta; ollydbg*; pe explorer*; pe-bear; peid; \
            perfview; pestudio*; process explorer; process hacker*; process monitor; procexp; \
            procmon; radare2*; rammap; reclass*; reflector; regshot*; resource hacker; rizin; \
            scylla; serial port monitor*; smartsniff*; spy++*; superluminal*; \
            support center onetrace; synalyze it*; sysinternals*; system informer*; tailblazer; \
            tcpdump*; tcpview; tracy; tracy profiler*; tshark; unicorn; upx*; \
            usb device tree viewer*; usblyzer*; usbpcap*; valgrind*; very sleepy*; vmmap; \
            volatility*; vtune*; whocrashed*; windbg*; windows performance analyzer*; \
            windows performance recorder*; winhex*; winobj; winspy*; wireshark*; wxhexeditor; \
            x-ways*; x32dbg*; x64dbg*; x96dbg",
    ids: &[],
    programs: &[],
};
