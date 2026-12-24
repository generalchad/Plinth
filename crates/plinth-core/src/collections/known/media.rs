//! Music, video, and reading: the names this theme's apps go by.

use super::Known;

pub(super) const MUSIC: Known = Known {
    heading: "Music",
    names: "aimp; airpods*; amarok; amazon music; anghami; apple music; audacious; audials*; \
            audiomack; audiorelay; audirvana*; audius; bandcamp; beats updater; beets; \
            bluesound*; bluos controller; boom 3d*; boomplay; bose music; cider 2; clementine; \
            cloudmusic; creative app; deadbeef; deezer; dolby access; dolby atmos*; dopamine; \
            dts headphone*; dts sound unbound; eartrumpet; easytag; equalizer apo*; feishin; \
            finamp; foobar2000; fxsound*; gaana; galaxy buds; genius; groove music; harmonoid; \
            heos; hibiki; hqplayer*; iheartradio; itunes; jabra*; jaikoz; jellyamp; jiosaavn; \
            joox; jriver media center*; kid3*; kkbox; kugou*; kuwo*; last.fm; \
            last.fm scrobbler*; line music; listen1; lrcget; lx music*; lyricify*; \
            lyrics finder; magicpods; media player; mediamonkey*; melon player; minilyrics*; \
            mixcloud; moosync; mp3tag*; museeks; musicbee; musicbrainz picard; musixmatch; \
            musixmatch desktop; nahimic*; namida; napster; ncm; netease cloud music; \
            noteburner*; one tagger; pandora; pano scrobbler; peace equalizer*; plexamp; qmmp; \
            qobuz; qq music; qqmusic; quod libet; realtek audio*; realtek hd audio*; roon; \
            roon remote; shazam; sidify*; songkong; sonic studio*; sonic suite*; sonixd; sonos*; \
            sony | headphones connect; sound blaster*; soundcloud; soundswitch; soundwire*; \
            spotify; spotify - web player: music for everyone; spotube; stationripper; \
            steelseries gg sonar; strawberry; strawberry music player*; streamripper; \
            sublime music; supersonic; symfonium; tag&rename; tagscanner; tauon*; tidal; \
            toastify; toastify-*; tunemobie*; volume2; wacup; web scrobbler; winamp*; \
            windows media player*; wynk music; yamaha musiccast*; yandex music; yesplaymusic; \
            youtube music; youtube music desktop app; youtube music for desktop; ytmdesktop*; \
            zune*",
    ids: &["microsoft.windows.mediaplayer32", "microsoft.zunemusic_*"],
    programs: &["wmplayer.exe"],
};

pub(super) const STREAMING: Known = Known {
    heading: "Movies and TV",
    names: "7plus; 9now; abc iview; abema*; all 4; amazon prime video*; amc+; anilab; aniyomi; \
            apple tv; apple tv+; ard mediathek; arte; at&t tv; atresplayer; bbc iplayer; \
            bilibili; britbox; bstation; canal+; cbc gem; channel 4; channels; claro video; \
            criterion channel; crunchyroll; curiositystream; d anime store; dailymotion; dazn; \
            directv*; discovery plus; discovery+; disney plus; disney+; disney+ hotstar; \
            dropout; dtv; dvblink*; dvbviewer*; emby*; espn+; ez grabber; f1 tv; \
            fandango at home; filmin; films & tv; floatplane*; foxtel*; france tv; freetube; \
            freevee; fubo*; fubotv; funimation; globoplay; google play movies*; google tv; \
            grayjay; hauppauge wintv*; hayase; hbo go; hbo max; hbo now; hdhomerun*; hidive; \
            hotstar; hulu; iptv smarters*; iptvnator; iqiyi*; itv hub; itvx; jellyfin*; \
            jiocinema; joyn; kanopy; kayo sports; kodi; letterboxd; magenta tv; max; \
            mediaportal*; mediaset infinity; megacubo; minitube; miru; mlb.tv; molotov; \
            movies & tv; movies anywhere; movistar+; mubi; mx player; my iptv player; my5; \
            mycanal; mytube*; nba league pass; nebula; netflix; nextpvr*; nfl+; niconico; now; \
            now tv; odysee; opentubex; optimum tv; ott navigator; paramount plus; paramount+; \
            peacock; peacock tv; perfect player; philo; plex; plex for windows; plex htpc; \
            pluto tv; prime video*; progdvb*; progtv*; raiplay; rakuten tv; rakuten viki; roku; \
            rtl+; rtve play; rumble; sagetv; sbs on demand; seanime*; shiru; showtime; shudder; \
            simple tv; sky go; sling; sling tv*; sonyliv; spectrum tv; streamlink twitch gui; \
            stremio*; tablo; taiga; tencent video; the criterion channel; the roku channel; \
            tivimate; trakt; tubi*; tver; tvnow; twitch; u-next; vimeo; viu; vix; vlive; voot; \
            vrv; vudu; waipu.tv; wetv; weverse; wintv*; xfinity stream; youku; youtube; \
            youtube kids; youtube premium; youtube tv; zattoo; zdf mediathek; zee5",
    ids: &[
        "4df9e0f8.netflix_*",
        "amazonvideo.primevideo_*",
        "disney.37853fc22b2ce_*",
        "microsoft.zunevideo_*",
    ],
    programs: &[],
};

pub(super) const PLAYER: Known = Known {
    heading: "Media players",
    names: "5kplayer*; aiseesoft blu-ray player*; allplayer*; arcsoft totalmedia*; \
            aurora blu-ray*; baka mplayer; bs.player*; bsplayer*; cd player; celluloid; \
            codec tweak tool; corel windvd*; cyberlink powerdvd*; daum potplayer*; deovr*; \
            divx*; dragon player; dvd player; dvdfab player*; ffdshow*; gom player*; gom vr*; \
            gridplayer; haali*; haruna; iina; insta360 player; k-lite codec pack*; kaffeine; \
            kmplayer*; lav audio configuration; lav filters*; lav splitter configuration; \
            lav video configuration; leawo*; light alloy; macgo*; madvr*; media player; \
            media player classic*; mediainfo*; memento; mpc-be*; mpc-hc*; mpc-qt; mpv; mpv.net; \
            nero mediahome*; playerfab*; plex media player; potplayer*; powerdvd*; qmplay2; \
            quicktime*; realplayer*; realtimes*; ricoh theta*; rise player; screenbox*; skybox; \
            skybox vr*; smoothvideo project*; smplayer; smtube; splayer; stellar player; \
            stellarplayer; svp*; syncplay; the kmplayer; totalmedia*; tvtime; umplayer; vlc; \
            vlc media player; vlc media player skinned; vr player; whirligig; \
            windows dvd player; windows media center; windows media player*; windvd*; xine; \
            xvid*; zoom player*",
    ids: &[
        "microsoft.windows.mediaplayer32",
        "microsoft.windowsdvdplayer_*",
        "microsoft.zunemusic_*",
    ],
    programs: &["vlc.exe", "wmplayer.exe"],
};

pub(super) const PODCAST: Known = Known {
    heading: "Podcasts, radio, and audiobooks",
    names: "adobe podcast; alitu; anchor; antennapod; apple podcasts; audacy; audible*; \
            audioblocks; audiobooks.com; audiobookshelf; auphonic*; bbc sounds; bookplayer; \
            castbox; castro; cpod; cumulonimbus; doughnut podcast*; goodpods; google podcasts; \
            gpodder*; grover; himalaya; hindenburg*; iheartradio; kasts; libation; libro.fm; \
            luminary; mytuner radio*; npr one; odio; openaudible*; openlibrary; overcast; \
            player fm; pocket casts; pocketcasts; podbean; podcast addict; podcastle*; podcasts; \
            radio garden; radio paradise; radio.net; radiodroid; radiosure*; rarmaradio*; \
            riverside; screamer radio; shortwave radio; sirius xm; siriusxm*; \
            smart audiobook player; snipd; spotify for podcasters; squadcast; stitcher; \
            tapinradio*; tunein*; wondery; ximalaya; ximalaya fm; zencastr",
    ids: &[],
    programs: &[],
};

pub(super) const BOOK: Known = Known {
    heading: "Books and comics",
    names: "adobe digital editions*; alexandria; amazon kindle; apple books; balabolka*; \
            blinkist; bookfunnel; bookfusion; bookmate; bookshelf; bookviser*; booxdrop; \
            calibre*; cdisplay ex; cdisplayex*; comic seer; comicrack*; comictagger; comixology; \
            cool reader*; coolreader*; cover - comic reader; dc universe infinite; \
            dolphin easyreader*; e-book editor; e-book viewer; ebook viewer; epubreader*; \
            everand; fbreader*; foliate; freda*; goodreads; google play books; hakuneko*; \
            honeyview; houdoku; ibooks; icecream ebook reader*; ivona reader*; kapowarr; kavita; \
            kindle; kindle for pc; kiwix*; kobo; kobo books; kobo desktop; komga; koodo reader; \
            kortext*; libby; librera; litres; lrf viewer; manga plus*; mangadex; \
            marvel unlimited; mcomix*; microsoft reader; mihon; mobipocket reader*; \
            moon+ reader; mylar*; naturalreader*; neat reader; neatreader; neeview; nook; \
            o'reilly; opencomic; overdrive; panels; perfect viewer; perlego; pocketbook*; \
            project gutenberg; read aloud; readaloud; readera; readest; remarkable; ridi; \
            ridibooks; royal road; scribd; send to kindle; send-to-boox; shonen jump; sigil; \
            sony reader*; speechify; storygraph; storytel; suwayomi*; tachidesk*; tachiyomi*; \
            tapas; textaloud*; thorium; thorium reader; tolino*; tts reader; ttu reader; \
            vitalsource bookshelf*; voice dream*; wattpad; webtoon; yacreader*; yacreaderlibrary",
    ids: &[],
    programs: &[],
};

pub(super) const PHOTOS: Known = Known {
    heading: "Photos and image viewers",
    names: "123 photo viewer; 500px; acdsee free*; acdsee photo studio home*; acdsee ultimate*; \
            adobe bridge*; adobe photoshop elements organizer*; amazon photos; apollo one; \
            awesome duplicate photo finder; bandiview*; billfish; camera; canon imagebrowser*; \
            canon utilities*; copytrans heic*; daminion*; digikam; duplicate photo cleaner*; \
            eagle; elements organizer*; ente; ente photos; excire*; ez photo; \
            faststone image viewer*; faststone maxview*; faststone photo resizer*; feh; flickr; \
            flickr uploadr; fotostation*; fsviewer; geeqie; google photos; gwenview; \
            heic converter*; honeyview; hydrus client; hydrus network; icloud photos; \
            imagebrowser*; imageglass*; imagine; imatch*; imazing heic converter; immich; \
            irfanview*; jpegview*; microsoft camera; microsoft photos*; mylio*; nikon transfer*; \
            nomacs*; object2vr*; pano2vr*; peakto*; pexels; phiewer; photo gallery; \
            photo slideshow*; photo supreme*; photo transfer app; photo viewer*; photoprism; \
            photos; photos legacy; photostructure; photosync*; phototheca*; picasa*; \
            pictureview*; picview; pixabay; pixave; pixea; playmemories home*; qimgv; \
            quick picture viewer; quicklook; qview; samsung gallery*; seer; shotwell; \
            similarimages; slideshow; smugmug*; stereophoto maker*; tagspaces; tagstudio; \
            thumbsplus*; unsplash; viewnx*; visipics; visual similarity duplicate image finder*; \
            vooki image viewer; vookiimageviewer; windows live photo gallery; \
            windows photo viewer; xnconvert; xnresize; xnview*; xnviewmp",
    ids: &[
        "microsoft.onedrive.photos_*",
        "microsoft.windows.photos_*",
        "microsoft.windowscamera_*",
    ],
    programs: &[],
};

pub(super) const CONVERTER: Known = Known {
    heading: "Converters and discs",
    names: "4videosoft*; aimersoft*; alcohol 120%*; alcohol 52%*; any video converter*; \
            anyburn*; anyconv; anydvd*; anymp4*; ashampoo burning studio*; astroburn*; \
            audiograbber; av1an; avanti; avstodvd*; bdinfo; blindwrite*; burnaware*; \
            cd & dvd label maker*; cd label*; cdburnerxp*; cdex; clonebd*; clonecd*; clonedvd*; \
            convertio; convertxtodvd*; coolutils*; cuetools*; cyberlink power2go*; \
            daemon tools*; dbpoweramp*; deepburner*; digiarty*; doxillion*; drmare*; \
            dvd author*; dvd decrypter; dvd flick*; dvd shrink*; dvdfab*; dvdstyler*; \
            easy cd-da extractor*; easy media creator*; epubor*; exact audio copy*; \
            express burn*; express rip*; express zip; ezcd audio converter*; ezcddax*; \
            fairstars*; fastflix; ffmpeg batch av converter*; ffmpeg gui; file converter; \
            fileconverter; format factory*; formatfactory*; fre:ac; freac; free any burn; \
            freemake*; gmkvextractgui; handbrake*; imgburn; infrarecorder; labelflash*; \
            lamedrop; lamexp; lightscribe*; lossless audio checker; makemkv*; mediahuman*; \
            mediashow*; megui; mkvcleaver; mkvtoolnix*; movavi converter*; \
            movavi video converter*; mp4box; my mp4box gui; nero*; nmkoder; nvencc; ondesoft*; \
            pandoc*; pixillion*; power2go*; prism video converter*; redfox*; ripbot264*; roxio*; \
            shutter encoder*; slysoft*; starburn; staxrip*; streamfab*; super*; surething*; \
            switch sound file converter*; tipard*; toast titanium*; total audio converter*; \
            total image converter*; total video converter*; true burner; tsmuxegui; tsmuxer*; \
            tunefab*; tunes kit*; tuneskit*; ultimate epubor*; uniconverter*; unifab*; \
            vidcoder*; videoproc converter; vidmore*; viwizard*; vso*; winlame; winx*; \
            wondershare uniconverter*; xld; xmedia recode*; xrecode*; xreveal; yamb",
    ids: &[],
    programs: &[],
};

pub(super) const MEDIA_SERVER: Known = Known {
    heading: "Media servers",
    names: "airfoil*; airsonic*; ampache; asset upnp*; bubbleupnp server*; calibre-web; \
            channels dvr*; couchpotato; dispatcharr; dlna server; ember media manager; \
            emby server*; filebot; fileflows*; funkwhale; headphones; home media server; \
            icecast*; icecast2; jellyfin server*; jellyfin tray app; jellyseerr; koel; \
            logitech media server; lyrion music server; madsonic; media companion; mediaelch; \
            mediamtx; medusa; minimserver*; mstream*; mylar3; navidrome; ombi; organizr; \
            overseerr; owncast; playon*; plex media server; ps3 media server; roon bridge; \
            roon server; roonserver; serviio*; shairport4w; shoutcast*; sickbeard; sickchill; \
            snapcast; snapserver; squeezebox server; subsonic; tautulli; tdarr*; therenamer; \
            threadfin; tinymediamanager*; tuneblade*; tv rename; tversity*; tvheadend; tvrename; \
            twonky*; twonkymedia*; universal media server; unmanic; wild media server; xteve",
    ids: &[],
    programs: &[],
};
