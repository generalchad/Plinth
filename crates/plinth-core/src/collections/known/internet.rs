//! Internet and communication: the names this theme's apps go by.

use super::Known;

pub(super) const BROWSER: Known = Known {
    heading: "Web browsers",
    names: "360 browser; adspower*; aloha; aloha browser; arc; avast secure browser; \
            avg secure browser; avira secure browser; basilisk; beaker browser; biscuit; blisk; \
            brave; brave browser; brave nightly; brave origin; browseros; catsxp; \
            ccleaner browser; cent browser; chatgpt atlas; chrome; chromium; coc coc; colibri; \
            comet; comodo dragon; comodo icedragon; cromite; cốc cốc; dia browser; dooble; \
            duckduckgo; ecosia; ecosia browser; epic privacy browser; falkon; firefox; \
            firefox developer edition; firefox esr; firefox nightly; firefox private browsing; \
            floorp*; ghost browser; gologin*; google chrome; google chrome canary; \
            google chrome dev; helium; internet explorer; iron; island; k-meleon; kiwi browser; \
            konform browser; konqueror; ladybird; librewolf*; lunascape*; lynx; maxthon*; \
            mercury; microsoft edge; microsoft edge canary; microsoft edge dev; midori; min; \
            mozilla firefox; mullvad browser; multilogin*; naver whale; netscape navigator; \
            norton private browser; nyxt; opera; opera air; opera browser; opera crypto browser; \
            opera gx; opera gx browser; opera neon; opera one; orion; otter browser; pale moon; \
            perplexity comet; polypane; puffin*; qq browser; qutebrowser; responsively*; \
            samsung internet; seamonkey; sidekick; sigmaos; sizzy; sleipnir*; slimjet; \
            sogou explorer; srware iron; supermium; talon browser; thorium; tor browser; torch; \
            torch browser; uc browser; ulaa; ungoogled chromium; vivaldi*; waterfox*; wavebox; \
            whale; yandex; yandex browser; zen; zen browser",
    ids: &[],
    programs: &["iexplore.exe"],
};

pub(super) const EMAIL: Known = Known {
    heading: "Email",
    names: "addy.io; airmail; anonaddy; aol mail; betterbird; bigpond mail; blue mail; bluemail; \
            canary mail; claws mail; edison mail; electronmail; em client; eudora*; fastmail; \
            foxmail; front; geary; gmail; gmx mail; google mail; groupwise*; hcl notes*; hey; \
            hotmail; hushmail; ibm notes*; icloud mail; kiwi for gmail*; kmail; lotus notes*; \
            mail.ru; mailbird; mailbox.org; mailchimp; mailfence; mailpile; mailplane; \
            mailspring; mailwasher*; meru; microsoft outlook; mimestream; mozilla thunderbird*; \
            myemail*; netease mail master; newton; novell groupwise*; opera mail; outlook; \
            outlook (classic); outlook (new); outlook express; outlook for windows; \
            pegasus mail; polymail; pop peeper*; popcorn; popfile; poppeeper; postbox*; posteo; \
            proton mail; proton mail bridge; protonmail; shortwave; simplelogin; spamfighter*; \
            spamihilator; spark; spark desktop; spark mail; startmail; superhuman; sylpheed; \
            the bat!*; thunderbird; touchmail; tuta mail; tutanota; web.de mail; \
            windows live mail*; windows mail; xfinity connect; yahoo mail; yandex mail; \
            zimbra desktop; zoho mail; zoho mail - desktop",
    ids: &[
        "microsoft.outlookforwindows_*",
        "microsoft.windowscommunicationsapps_*!microsoft.windowslive.mail",
    ],
    programs: &["outlook.exe"],
};

pub(super) const CHAT: Known = Known {
    heading: "Chat and messaging",
    names: "64gram desktop; adiirc; adium; airmessage; all-in-one messenger; armcord; ayugram*; \
            beebeep; beeper*; bluebubbles; bopup*; botim; briar*; caprine; chanty; character.ai; \
            chatwork; cinny; cisco jabber; cliq; commet; conversations; delta chat; deltachat; \
            dingtalk; discord; discord canary; discord ptb; discourse; element; element desktop; \
            elsewhere; facebook messenger; feishu; ferdi; ferdium; flock; fluffychat; forkgram; \
            franz; gajim; gitter; google chat; google messages; guilded; hamsket; hcl sametime*; \
            hexchat; ibm sametime; icq*; im+; imo; imo messenger; instagram direct; irccloud; \
            irssi; jabber; jami; kakao work; kakaotalk; keet; keybase; kik; konversation; \
            kopete; kotatogram desktop; kvirc; lan messenger; lark; legcord; line; line desktop; \
            line works; mattermost; messenger; mightytext; miranda im; miranda ng; mirc; \
            mumble*; mysms; neochat; nextcloud talk; nheko; olvid; output messenger; phone link; \
            pidgin; psi; psi+; pulse sms; pumble; pushbullet; qq; qqnt; qtox; quassel*; \
            raidcall; rakuten viber; rambox*; revolt; ripcord; rocket.chat; roger wilco; ryver; \
            schildichat; session; signal; signal desktop; silent phone; simplex chat; singlebox; \
            skred; slack; softros lan messenger; spike; squiggle; steam chat; stoat; symphony; \
            symphony messaging; synology chat; teamspeak*; telegram; telegram desktop; \
            tencent qq; threema*; tim; trillian*; twist; typetalk; unigram; utox; vencord*; \
            ventrilo; vesktop; viber; webcatalog; webcord; wechat; wecom; weechat; weixin; \
            weixin work; whatsapp*; wickr*; wire; workplace; workplace chat; workvivo; xfire; \
            yahoo messenger; zalo; zalo pc; zangi; zoho cliq; zulip",
    ids: &["5319275a.whatsappdesktop_*", "microsoft.yourphone_*"],
    programs: &[],
};

pub(super) const MEETING: Known = Known {
    heading: "Calls and meetings",
    names: "3cx*; 8x8 meet; 8x8 work; adobe connect*; aircall; aircall workspace; amazon chime; \
            avaya*; bigbluebutton; blink; bluejeans*; bria; camo; camo studio; chime; \
            cisco ip communicator; cisco webex*; clickmeeting; coscreen; demio; dialpad; \
            dialpad meetings; droidcam*; drovio; duckly; ecamm*; ekiga; epoccam; facetime; \
            gather town; google duo; google meet; goto; goto meeting; gotomeeting; gotowebinar; \
            grasshopper; iriun webcam; ivcam; jami; jitsi*; join.me; krisp; lifesize*; \
            linphone*; livestorm; logi capture; logi tune; logitech capture; loom; lync; \
            manycam*; microsip; microsoft lync*; microsoft teams*; mitel*; mmhmm; nextiva*; \
            nvidia broadcast; ooma*; pexip*; phoner; phonerlite; poly lens; polycom*; \
            proton meet; readytalk; realpresence*; ringcentral*; sangoma*; sipgate*; skype*; \
            snap camera; spatialchat; starleaf; start zoom; teams; tencent meeting; tuple; \
            uberconference; use together; vidyo*; vonage*; voov meeting; webex; webex meetings; \
            whereby; x-lite; xsplit vcam; zoho meeting*; zoiper*; zoom; zoom meetings; \
            zoom rooms; zoom workplace",
    ids: &[
        "microsoft.microsoftteams_*",
        "microsoft.skypeapp_*",
        "msteams_*",
    ],
    programs: &["lync.exe"],
};

pub(super) const SOCIAL: Known = Known {
    heading: "Social media",
    names: "9gag; amino; artstation; badoo; behance; bereal; bilibili; bluesky; bumble; \
            chatterino*; chatty; clubhouse; damus; deck.blue; deviantart; discourse hub; douyin; \
            dribbble; facebook; facebook dating; facebook gaming; flickr; goodreads; grindr; \
            hacker news; hootsuite; imgur; instagram; kaiteki; ko-fi; kuaishou; lemmy; \
            letterboxd; linkedin; locket; marco polo; mastodon; meetup; meta business suite; \
            metricool; misskey; nextdoor; nostr*; ok.ru; okcupid; patreon; pinterest; pixelfed; \
            quora; ravelry; reddit; rednote; sengi; snapchat; sprout social; strava; tapatalk; \
            threads; tiktok; tiktok live studio; tinder; tokodon; tumblr; tweetdeck; twitch; \
            twitter; untappd; vk; vk messenger; weibo; whalebird; x; x pro; xiaohongshu",
    ids: &[],
    programs: &[],
};

pub(super) const NEWS: Known = Known {
    heading: "News and feeds",
    names: "abc news; akregator; al jazeera; ap news; apple news; ars technica; \
            associated press; awasu; bbc; bbc news; bleacher report; bloomberg news; cbs news; \
            cnn; der spiegel; el pais; el país; espn; euronews; feeddemon; feedly; feedreader; \
            financial times; flashscore; flipboard; fluent reader*; fotmob; fox news; freshrss; \
            google news; grabit*; ground news; inoreader; le monde; liferea; livescore; magzter; \
            microsoft news; miniflux; mlb; msn; nba; nbc news; netnewswire; news; newsbin*; \
            newsblur; newsboat; newsbreak; newsflow; newsleecher; nextgen reader; nfl; \
            nhk world; nhl; npr; nytimes; omea reader; onefootball; politico; pressreader; \
            quiterss; raven reader; readkit; readly; reeder; reuters; rss bandit; rss guard; \
            rssowl*; rssowlnix; sky news; smartnews; substack; techmeme; the athletic; \
            the economist; the guardian; the new york times; the old reader; the verge; \
            the wall street journal; the washington post; tiny tiny rss; usa today; \
            usenet explorer; wsj; xnews; zinio",
    ids: &[
        "microsoft.bingfinance_*",
        "microsoft.bingnews_*",
        "microsoft.bingsports_*",
    ],
    programs: &[],
};

pub(super) const AI: Known = Known {
    heading: "AI assistants",
    names: "aionui; antigravity; anythingllm; automatic1111*; backyard ai; blackbox ai; boltai; \
            chai; character.ai; chat with rtx; chatall; chatbox*; chatgpt; chatgpt classic; \
            chatrtx; chatwise; cherry studio; civitai; claude; claude desktop; codex; comfyui*; \
            copilot; copy.ai; deepseek*; diffusionbee; doubao; draw things; easy diffusion; \
            eigent; elevenlabs; enconvo; ernie bot; faraday; flowise; fooocus; gemini; genspark; \
            google ai studio; google gemini; gpt4all; grammarlygo; grok; harpa ai; heygen; \
            hugging face; ideogram; invoke community edition; invokeai*; jan; kaiber; khoj; \
            kimi; kobold; koboldcpp; langflow; le chat; leonardo.ai; librechat; lm studio; \
            lobechat; lobehub; meta ai; microsoft 365 copilot; microsoft copilot; midjourney; \
            mistral; msty*; n8n; nextchat; notebooklm; nvidia chatrtx; ollama; oobabooga; \
            open webui; opencode; perplexity; phind; pinokio; poe; qwen*; raycast ai; remove.bg; \
            reor; replika; replit ai; rytr; stability matrix; stable diffusion*; suno; \
            synthesia; tabnine; text generation web ui; topaz*; typingmind; udio; upscayl; \
            voicemod ai; wolfram alpha; writesonic; you.com",
    ids: &[
        "microsoft.copilot_*",
        "microsoft.windows.ai.copilot.provider_*",
    ],
    programs: &[],
};

pub(super) const CLOUD_STORAGE: Known = Known {
    heading: "Cloud storage",
    names: "air explorer*; air live drive*; alipan; aliyundrive; amazon drive; amazon photos; \
            backup and sync from google; baidu netdisk; baidunetdisk; box; box drive; \
            box for office; box sync; box tools; boxcryptor*; citrix files*; cozy drive; \
            cryptomator; degoo; dropbox*; dukto*; egnyte*; expandrive*; feem*; filen*; \
            frame.io*; google drive; google photos; google quick share; hidrive; hightail; \
            icedrive*; icloud; icloud drive; icloud photos; idrive*; insync; internxt*; \
            jottacloud; koofr*; landrop; leitz cloud; localsend; lucidlink*; magentacloud; \
            magic wormhole; mail.ru cloud; mediafire*; mega; megasync; microsoft onedrive; \
            mountain duck*; multcloud; netdrive*; nextcloud*; nitroshare; nordlocker; odrive; \
            onedrive*; owncloud*; pairdrop; pcloud*; proton drive; qnap qfinder pro; qsync*; \
            quick share; raidrive*; rclone browser; rcloneview; resilio sync*; samsung flow; \
            seadrive; seafile*; send anywhere; sharedrop; sharefile*; snapdrop; spideroak*; \
            spideroakone; storj*; sugarsync*; sync; sync.com; syncplicity*; syncthing*; \
            syncthingtray; synctrayzor; synology assistant; synology drive*; terabox; tresorit*; \
            warp; warpinator; webdrive; weiyun; wetransfer; yandex disk; yandex.disk",
    ids: &[
        "microsoft.microsoftskydrive_*",
        "microsoft.sharepoint*",
        "microsoft.skydrive.desktop",
    ],
    programs: &[],
};

pub(super) const DOWNLOAD: Known = Known {
    heading: "Downloads and torrents",
    names: "4k image compressor; 4k stogram; 4k tokkit; 4k video downloader*; 4k youtube to mp3; \
            ab download manager; abdownloadmanager; airdc++; allavsoft; amule; \
            any video downloader; ares galaxy; aria2*; ariang*; bazarr; biglybt*; bitcomet*; \
            bittorrent*; bulk image downloader; by click downloader; clipgrab; cyotek webcopy; \
            dc++; deluge; download accelerator plus; eagleget; emule*; fast download manager; \
            fdm; flashget*; free download manager*; freemake video downloader; freenet; \
            frostwire*; gallery-dl; getgo download manager*; gopeed; halite; hitomi downloader; \
            httrack*; hyphanet; i2p*; internet download manager*; jackett; jdownloader*; \
            ktorrent; lidarr; limewire*; mediahuman youtube downloader; \
            mediahuman youtube to mp3 converter; motrix*; motrixnext; neat download manager; \
            nickvision parabolic; nicotine+; ninja download manager; nzb*; nzbget*; \
            offline explorer*; open video downloader; orbit downloader; overseerr; parabolic; \
            persepolis*; picotorrent; popcorn time; popcorn-time; prowlarr; qbittorrent*; \
            radarr; readarr; retroshare; ripme; sabnzbd*; shareaza; snapdownloader; sonarr; \
            soulseek*; soulseekqt; stacher*; tartube; tixati; transmission; \
            transmission qt client; transmission remote*; tribler; uget; utorrent*; vidbee; \
            videoproc converter*; vuze*; webtorrent*; wget*; winhttrack*; \
            xtreme download manager*; xunlei; youtube-dl*; yt-dlg; yt-dlp*; \
            ytd video downloader*; ytdownloader; zeronet; µtorrent*",
    ids: &[],
    programs: &[],
};

pub(super) const SHOPPING: Known = Known {
    heading: "Shopping and food",
    names: "adidas; afterpay; alibaba.com; aliexpress; allegro; allrecipes; amazon; \
            amazon business; amazon shopping; anylist; asos; best buy; bol.com; bring!; \
            camelcamelcamel; cookbook; copymethat; costco; craigslist; deliveroo; depop; \
            domino's*; doordash; ebay; etsy; facebook marketplace; flipkart; grocy*; groupon; \
            grubhub; gumtree; hellofresh; ibotta; ikea; instacart; jd.com; just eat; klarna; \
            lazada; letgo; living cookbook; mastercook*; mcdonald's; mealime; mercado libre; \
            mercadolibre; mercari; my cookbook; newegg; nike; offerup; olx; opentable; \
            out of milk; paprika; paprika recipe manager*; paypal honey; pinduoduo; pizza hut; \
            poshmark; postmates; rakuten; recipe keeper*; retailmenot; samsung food; seamless; \
            shein; shopee; slickdeals; starbucks; stockx; tandoor*; taobao; temu; uber eats; \
            vinted; walmart; wayfair; yelp; zalando",
    ids: &[],
    programs: &[],
};

pub(super) const TRAVEL: Known = Known {
    heading: "Maps, travel, and weather",
    names: "a better routeplanner; accuweather; agoda; airbnb; alltrails; american airlines; \
            amtrak; apple maps; bing maps; blablacar; booking.com; breezy weather; \
            british airways; carrot weather; citymapper; comaps; cumulus; cumulusmx; \
            db navigator; easyjet; expedia; flightaware*; flightradar24; flixbus; \
            forecast center; foreflight; gaia gps; garmin basecamp; garmin express; \
            garmin mapsource; gasbuddy; google earth*; google maps; gr2analyst*; gr3*; \
            grlevel2 analyst; grlevel3; here wego; hostelworld; hotels.com; kayak; komoot; \
            little navmap; lufthansa; lyft; mapinstall; mapquest; maps; maps.me; mapsource; \
            meteoblue; moovit; msn weather; mydrive connect; navigraph*; navionics*; opencpn; \
            openstreetmap; organic maps; outdooractive; parkmobile; plugshare; polar view; \
            priceline; radarscope; rainviewer; ridewithgps; roadtrippers; rome2rio; ryanair; \
            seaclear*; simbrief*; simple weather; skydemon*; skyscanner; sncf connect; \
            southwest airlines; strava maps; supercell wx; the weather channel; tomtom*; \
            trainline; tray weather; tripadvisor; tripit; trivago; uber; united airlines; \
            ventusky; volanta; vrbo; waze; weather; weather bar; weather channel; \
            weather display; weather underground; weatherbug*; weathercat; wikivoyage*; \
            windows maps; windy.com",
    ids: &[
        "microsoft.bingtravel_*",
        "microsoft.bingweather_*",
        "microsoft.windowsmaps_*",
    ],
    programs: &[],
};

pub(super) const VPN: Known = Known {
    heading: "VPN and private networks",
    names: "adguard home; adguard vpn; airvpn; amneziavpn; amneziawg; anyconnect; atlas vpn; \
            atlasvpn; avast secureline vpn; avg secure vpn; avira phantom vpn; aws vpn client; \
            azure vpn client; barracuda; barracuda network access*; barracuda vpn*; \
            big-ip edge client*; bitdefender vpn; calyx vpn; check point endpoint*; \
            cisco anyconnect*; cisco secure client*; citrix gateway; citrix secure access; \
            clash; clash for windows*; clash nyanpasu*; clash verge*; clearvpn; cloudflare one*; \
            cloudflare warp; cloudflare zero trust; cyberghost*; dnscrypt*; eddie; eduvpn*; \
            expressvpn*; f-secure freedome*; f5 access; firezone; flclash; forticlient*; geph; \
            global vpn client; globalprotect; hamachi; happ; headscale; hiddify*; hide.me vpn; \
            hma*; hotspot shield*; ipvanish*; ivanti secure access*; ivpn; karing; \
            kaspersky secure connection; kaspersky vpn*; keepsolid vpn unlimited; \
            logmein hamachi; malwarebytes privacy*; mcafee vpn; mihomo party; mozilla vpn; \
            mullvad vpn; ncp secure*; nebula; nekobox; nekoray; netbird; netextender; netmaker*; \
            netskope*; nextdns; nordlayer; nordvpn*; norton secure vpn; norton vpn; onionshare; \
            openconnect*; openvpn*; orbot; outline client; outline manager; pia; pritunl; \
            privadovpn; private internet access; privatevpn; privoxy; proton vpn; protonvpn; \
            proxifier*; proxycap; psiphon*; pulse secure*; purevpn*; radmin vpn; riseup vpn; \
            shadowsocks*; shrew soft*; simple dnscrypt; sing-box; softether*; sonicwall*; \
            sophos connect; surfshark*; tailscale*; tor; torguard*; tunnelbear*; tunnelblick; \
            tunsafe; twingate*; ultrasurf; v2ray*; v2rayn; viscosity; vpn by google*; \
            vpn unlimited; vyprvpn*; warp; watchguard*; windscribe*; wireguard*; wiresock*; \
            yogadns; zerotier*; zscaler*",
    ids: &["microsoft.azurevpn_*"],
    programs: &[],
};

pub(super) const REMOTE: Known = Known {
    heading: "Remote access",
    names: "action1*; aeroadmin; airdroid*; amazon dcv*; amazon workspaces*; ammyy admin; \
            anydesk; asbru*; atera*; aweray*; barrier; beyondtrust*; bomgar*; \
            chrome remote desktop; citrix receiver*; citrix workspace*; connectwise*; crossdesk; \
            datto*; deskflow; deskin; deskreen; devolutions*; duet; duet display*; dwagent; \
            dwservice*; exceed; exceed ondemand*; exceed turbox*; getscreen; \
            google chrome remote desktop; gotomypc; guacamole; helpwire; hoptodesk; hp anyware*; \
            input director*; input leap; input-leap; iperius remote; kaseya*; logitech flow; \
            logmein*; luna display; mesh agent; meshcentral*; \
            microsoft garage mouse without borders; microsoft remote desktop; mobaxterm*; \
            mouse without borders*; mremoteng; nice dcv*; ninjaone*; ninjarmm*; no machine; \
            nomachine; omnissa horizon*; parsec; pcoip client; quick assist; radmin*; rdcman; \
            realvnc*; remmina; remote desktop; remote desktop connection; \
            remote desktop connection manager; remote desktop manager*; remote utilities*; \
            royal ts*; royalts*; rustdesk; screenconnect*; sharemouse; spacedesk*; splashtop*; \
            sunlogin; superdisplay; supremo; synergy; synergy 1*; synergy 3*; tactical rmm*; \
            teamviewer*; teradici*; terminals; thinlinc client; tigervnc*; tightvnc*; todesk; \
            turbovnc*; twomon*; ultraviewer; ultravnc*; vcxsrv; vmware horizon*; vnc server; \
            vnc viewer; windows 365; windows app; workspaces; x2go*; x410; xlaunch; xming; \
            zoho assist",
    ids: &[
        "microsoft.remotedesktop_*",
        "microsoft.windows.remotedesktop",
        "microsoftcorporationii.quickassist_*",
        "microsoftcorporationii.windows365_*",
    ],
    programs: &["mstsc.exe"],
};

pub(super) const FILE_TRANSFER: Known = Known {
    heading: "File transfer and SSH",
    names: "aeroftp; axway*; bitvise ssh*; cerberus ftp*; classic ftp; commander one; \
            copyhandler; core ftp*; coreftp*; crossftp*; cuteftp*; cyberduck; electerm; \
            extraputty; fastcopy; ffftp; filestash; filezilla*; fireftp; flashfxp*; forklift; \
            ftp rush; globalscape*; kitty; mtputty; pageant; psftp; putty*; puttygen; richcopy; \
            robo-ftp*; robocopy gui; securecrt*; securefx*; sftp net drive*; sftpgo; smartftp*; \
            solar-putty; solarwinds tftp*; ssh fs*; sshfs*; supercopier; superputty; syncplify*; \
            tabby; tectia*; teracopy; termius*; tftpd*; ultracopier; warpgate; wing ftp server; \
            winscp; ws_ftp*; xftp*; xlight ftp server; xmanager*; xshell*; ycopy",
    ids: &[],
    programs: &[],
};
