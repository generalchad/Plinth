//! Work and office: the names this theme's apps go by.

use super::Known;

pub(super) const OFFICE: Known = Known {
    heading: "Office",
    names: "ability office*; abiword; access; airtable; beautiful.ai; calligra*; \
            collabora office*; corel wordperfect*; database compare*; easyworship*; excel; \
            focusky; freeoffice*; gnumeric; google docs; google sheets; google slides; grist; \
            hancom office*; hangul*; hanword; infopath*; libreoffice; libreoffice base; \
            libreoffice calc; libreoffice draw; libreoffice impress; libreoffice math; \
            libreoffice writer; mentimeter; microsoft 365; microsoft 365 (office); \
            microsoft 365 copilot; microsoft access; microsoft excel; microsoft loop; \
            microsoft onenote; microsoft powerpoint; microsoft project; microsoft publisher; \
            microsoft visio; microsoft word; mobioffice*; office; office language preferences*; \
            officesuite*; onenote; onlyoffice; onlyoffice desktop editors; onlyoffice documents; \
            openlp; openoffice; openoffice base; openoffice calc; openoffice draw; \
            openoffice impress; openoffice writer; opensong; planmaker*; polaris office*; \
            powerpoint; prezi*; proclaim; project; propresenter*; publisher; quattro pro*; \
            smartsheet; softmaker office*; softmaker presentations*; spreadsheet compare*; \
            ssuite*; sway; telemetry dashboard for office*; telemetry log for office*; \
            textmaker*; visio; word; wordpad; wordperfect*; wps office; wps presentation; \
            wps spreadsheets; wps writer; zoho sheet; zoho show; zoho workplace; zoho writer",
    ids: &[
        "microsoft.microsoftofficehub_*",
        "microsoft.office.infopath*",
        "microsoft.office.onenote_*",
        "microsoft.office.sway_*",
    ],
    programs: &[
        "excel.exe",
        "msaccess.exe",
        "mspub.exe",
        "onenote.exe",
        "powerpnt.exe",
        "visio.exe",
        "winproj.exe",
        "winword.exe",
        "wordpad.exe",
    ],
};

pub(super) const NOTES: Known = Known {
    heading: "Notes",
    names: "7 sticky notes; affine; amplenote; anytype; appflowy; bear; boost note; boox notes; \
            bundled notes; capacities; cherrytree; colornote; craft; cubox; davinci notes; \
            day one; daybook; diarium; diary book; docmost; drawboard notes; dynalist; \
            essentialpim*; evernote; flomo; fusebase; gnote; goodnotes; google keep; \
            google keep notes; granola; heptabase; heynote; ink to code; inkdrop; inkodo; \
            instapaper; joplin; journey; keepnote; kosmik; logseq; memos; microsoft journal; \
            milanote; mochi; mymind; mynotesku; nebo; nimbus note; notability; notable; notejoy; \
            noteshelf; notesnook; notezilla; notion; notion enhanced; nuclino; obsidian; \
            omnivore; one note; penbook; penzu; pinny notes; pocket; qownnotes; quillpad; \
            raindrop.io; readwise; readwise reader; reflect; remnote; rightnote; rnote; \
            roam research; samsung notes*; scapple; scrintal; simple sticky notes; simplenote; \
            siyuan; slab; slite; standard notes; standard notes beta; stickies; sticky notes*; \
            supernote partner; supernotes; tana; the journal; tiddlydesktop; tomboy*; treeline; \
            trilium notes; triliumnext; triliumnext notes; turtl; upnote; whizfolders*; \
            windows journal; wiznote; workflowy; xournal++; yinxiang biji; youdao note; \
            zim desktop wiki; zoho notebook",
    ids: &[
        "microsoft.microsoftjournal_*",
        "microsoft.microsoftstickynotes_*",
        "microsoft.office.onenote.memorypreview",
    ],
    programs: &[],
};

pub(super) const TASKS: Known = Known {
    heading: "Tasks and projects",
    names: "aha!; airfocus; akiflow; amazing marvin; any.do; anydo; asana; basecamp*; bitrix24; \
            checkvist; clickup; everdo; flow; focalboard; freedcamp; ganttproject; goblin tools; \
            google tasks; habitica; habitify; jira*; kanboard; linear; loop habit tracker; \
            lunatask; meistertask; merlin project; microsoft planner; microsoft project online; \
            microsoft to do; monday; monday.com; morgen; my life organized; mylifeorganized; \
            nirvana; nozbe*; omnifocus; omniplan; openproject; paymo; planka; planner; podio; \
            productboard; projectlibre; qtodotxt; quire; redbooth; remember the milk; routinery; \
            rtm; sleek; sunsama; super productivity; superlist; superproductivity; taskade; \
            tasks.org; taskwarrior*; teamwork*; things; ticktick; tiimo; todoist; \
            todoist for windows; todolist; todotxt.net; toodledo; trello; vikunja; wekan; \
            workona; wrike; wrike desktop app; zenkit*; zoho projects",
    ids: &["microsoft.planner_*", "microsoft.todos_*"],
    programs: &[],
};

pub(super) const CALENDAR: Known = Known {
    heading: "Calendars",
    names: "amie; cal.com; calendar; calendar task; calendly; chronos calendar; clockwise; \
            cron calendar; daybridge; desktop calendar; desktopcal; doodle; efcommander; \
            efficient calendar; fantastical; google calendar; hebcal; interactive calendar; \
            kalendar; kin calendar; korganizer; lightning; merkuro; muslim pro; my calendar; \
            notion calendar; one calendar; outlook calendar; proton calendar; rainlendar*; \
            reclaim.ai; rise calendar; simple calendar; teamup; time and date calendar; \
            timetree; vimcal; vueminder*; wall calendar; wincalendar",
    ids: &[
        "microsoft.m365companions_*!calendar",
        "microsoft.windowscommunicationsapps_*!microsoft.windowslive.calendar",
    ],
    programs: &[],
};

pub(super) const PDF: Known = Known {
    heading: "PDF tools",
    names: "abbyy finereader*; able2extract*; acrobat; acrobat reader*; adobe acrobat*; \
            adobe reader*; adobe sign; bluebeam revu*; bluebeam vu*; bullzip pdf printer; \
            cutepdf*; djview*; docfly; docusign; dopdf; drawboard pdf; dropbox sign; evince; \
            expert pdf*; foxit pdf*; foxit phantompdf*; foxit reader; gnome papers*; hammer pdf; \
            hellosign; ilovepdf*; infix pdf editor; jotform; kofax power pdf*; liquidtext*; \
            master pdf editor*; mobipdf; mupdf; nitro pdf*; nitro pro*; nitro reader; novapdf*; \
            nuance power pdf*; okular; pdf annotator*; pdf architect*; pdf arranger; pdf candy*; \
            pdf combine*; pdf converter elite*; pdf expert; pdf reader*; pdf redirect*; \
            pdf shaper*; pdf studio*; pdf suite*; pdf tools; pdf-over; pdf-tools; pdf-viewer; \
            pdf-xchange*; pdf24; pdf24 creator; pdf24 toolbox; pdfcraft; pdfcreator*; \
            pdfelement*; pdffiller; pdfgear; pdfill*; pdfkeeper; pdfsam*; power pdf*; primopdf; \
            qpdfview; readiris*; scribd; sejda pdf*; signnow; slim pdf reader; smallpdf; \
            soda pdf*; stdu viewer; stirling pdf; stirling-pdf; sumatrapdf; updf; windjview; \
            wondershare pdf reader; wondershare pdfelement*; xodo*",
    ids: &["microsoft.reader_*"],
    programs: &[],
};

pub(super) const DIAGRAM: Known = Known {
    heading: "Diagrams and whiteboards",
    names: "annotate!; ayoa; balsamiq*; blinkmind; boardmix; cmaptools; coggle; conceptboard; \
            conceptdraw*; creately; dia; diagrams.net; draw.io; drawdb; drawpad graphic design; \
            edraw mindmaster*; edrawmax*; edrawmind*; enterprise architect*; epic pen; \
            excalidraw; explain everything; figjam; freemind; freeplane; gaphor; gink; \
            google jamboard; graphviz*; gvedit; heptabase; imindmap*; ink2go; jamboard; klaxoon; \
            limnu; lucid; lucidchart; lucidspark; mermaid; microsoft whiteboard; milanote; \
            mindgenius*; mindmanager*; mindmaster; mindmeister; mindnode; mindomo; miro; \
            modelio; mural; openboard; pencil project; pixso whiteboard; plantuml*; \
            presentation pointer; scapple; screen highlighter*; simplemind*; sketchboard; \
            smartdraw*; smoothboard*; staruml; stormboard; thebrain; tldraw; umbrello; umlet; \
            visual paradigm*; vym; whimsical; whiteboard; wondershare edrawmax*; xmind*; \
            yed graph editor; zoomit",
    ids: &["microsoft.whiteboard_*"],
    programs: &["visio.exe"],
};

pub(super) const WRITING: Known = Known {
    heading: "Writing and publishing",
    names: "abricotine; adobe framemaker*; adobe incopy*; adobe indesign*; adobe robohelp*; \
            aeon timeline*; affinity publisher*; antidote*; arc studio*; atticus; axmath; \
            bakoma tex; bibisco; blogger; byword; campfire; caret; celtx; dabble; docbook*; \
            fade in*; final draft*; focuswriter; framemaker*; ghost; ghostwriter; ginger writer; \
            grammarly*; gummi; haroopad; help+manual*; helpndoc*; hemingway editor*; ia writer; \
            kile; kindle create; kindle previewer*; kit scenarist; languagetool*; livingwriter; \
            lucidpress; lyx; madcap flare*; manuskript; mark text; markdown monster; \
            markdownpad*; marktext; mathtype*; microsoft publisher; miktex*; novelwriter; \
            open live writer; overleaf; oxygen xml*; page plus*; pagemaker*; pageplus*; \
            panwriter; papyrus author; plottr; prowritingaid*; publisher; q10; quarkxpress*; \
            quillbot*; reedsy; remarkable; robohelp*; scientific workplace; scribus*; scrivener; \
            sigil; starc; story architect; storyboarder; storyist; studiobinder; substack; \
            swift publisher; tex live*; texmaker; texnicccenter; texniccenter; texstudio; \
            texworks; trelby; typora; ulysses; vellum; viva designer*; vnote; wattpad; \
            wavemaker; whitesmoke; windows live writer; winedt*; wordpress; wordpress.com; \
            wordtune; world anvil; writemonkey; writer; writerduet; writeroom; ywriter*; zettlr",
    ids: &[],
    programs: &[],
};

pub(super) const BUSINESS: Known = Known {
    heading: "Business and accounting",
    names: "adobe sign; adp*; airtable; amazon seller*; ariba*; bamboohr; bartender; \
            bartender designer*; bartender print*; bartender suite*; bill.com; billquick*; \
            bloomberg*; brother p-touch*; capital iq*; claris filemaker*; datev*; docusign; \
            drake tax*; dymo*; dynamics 365*; ebay*; etsy; exact online; expensify; \
            express accounts*; express invoice*; factset*; fedex ship manager*; filemaker*; \
            freshbooks; freshdesk; front; h&r block*; helpscout; hubspot*; intercom; \
            intuit quickbooks*; invoice ninja*; invoice2go; jtl-wawi; label factory*; \
            labelview*; lacerte*; lexisnexis; lexware*; looker*; manager.io; metabase; \
            microsoft dynamics*; microsoft power bi*; mycase; myob*; netsuite; odoo*; \
            oracle netsuite; p-touch*; paychex*; paypal; peachtree*; pipedrive; power bi*; \
            proseries*; qlik*; qlikview*; quickbooks*; refinitiv*; sage*; salesforce*; sap*; \
            shipstation; shopify*; snelstart; square dashboard; square point of sale; \
            stamps.com*; tableau*; tally*; tallyprime*; taxact*; taxcut*; taxslayer*; \
            teams rooms; timeco; turbotax*; ultratax*; ups worldship*; westlaw; wiso*; \
            woocommerce; workday; worldship; xero; zebradesigner*; zendesk*; zoho books; \
            zoho crm",
    ids: &[
        "microsoft.microsoftpowerbidesktop_*",
        "microsoft.microsoftpowerbiforwindows_*",
    ],
    programs: &[],
};

pub(super) const FOCUS: Known = Known {
    heading: "Time tracking and focus",
    names: "activitywatch*; alarm clock hd; alarms & clock; big stretch reminder; brain.fm; \
            break timer; breaktimer; caffeinated; caffeine; careueyes; clock; clockify*; \
            cold turkey*; dayboard; desktime; endel; everhour; eyecare*; eyeleo; f.lux; flocus; \
            focus keeper; focus to-do*; focusmate; focusme*; free alarm clock; \
            free countdown timer; freedom; freedom.to; hot alarm clock; hourglass; hubstaff*; \
            iris mini; kimai; ktimetracker; leechblock; lightbulb; manictime*; memtime; noisli; \
            pomodoro*; pomofocus; pomotroid; rescuetime; rize; selfcontrol; session timer; \
            snaptimer; stretchly; time doctor*; time out; timecamp*; timeular; tmetric*; toggl*; \
            workrave",
    ids: &["microsoft.windowsalarms_*"],
    programs: &[],
};

pub(super) const DICTATION: Known = Known {
    heading: "Dictation and transcription",
    names: "aqua voice; audionote*; avoma; braina*; descript; dictation.io; dragon; \
            dragon anywhere*; dragon home*; dragon legal*; dragon medical*; \
            dragon naturallyspeaking*; dragon professional*; dv; express dictate*; \
            express scribe*; fireflies*; ftw transcriber; granola; inqscribe; krisp*; \
            live captions; macwhisper; murmure; noted.; notta*; nuance dragon*; \
            olympus dictation*; openwhispr; otranscribe; otter; otter.ai; philips speechexec*; \
            philips speechlive*; read ai; sonix; sonocent audio notetaker; sound recorder; \
            speechnotes; superwhisper; talon; talon voice; tl; tldv; transcribe; transcribe!; \
            trint; typeless; typewhisper; voice recorder; voice typing; voiceattack*; voicebot; \
            voiceinc; whisper; whisperwriter; winscribe*; wispr flow; wisprflow",
    ids: &["microsoft.windowssoundrecorder_*"],
    programs: &["livecaptions.exe", "voiceaccess.exe"],
};

pub(super) const PRINTING: Known = Known {
    heading: "Printing and scanning",
    names: "avery; brother creative center; brother iprint&scan; brother scanncut*; \
            brother utilities; canon ij*; canon print*; canon quick menu; canon selphy*; \
            canvasworkspace; clickcharts; controlcenter3; controlcenter4; cricut design space; \
            design space; dnp*; easy photo print*; easy-photoprint*; epson event manager; \
            epson photo+*; epson print layout; epson scan*; epson scansmart*; epson smart panel; \
            fineprint; fujitsu scansnap*; hp click; hp easy start; hp photo creations; \
            hp photosmart*; hp print and scan doctor; hp scan*; hp smart; ij scan utility*; \
            konica minolta*; kyocera*; label maker; lexmark*; mf scan utility; \
            microsoft print to pdf; my image garden; naps2*; omnipage*; papercut*; paperport*; \
            paperstream*; poster printer; posteriza; print conductor; print management; \
            printmanagement; printnode; priprinter*; qimage*; rasterbator; readiris*; ricoh*; \
            roland cutstudio; samsung easy printer manager; samsung printer experience; scan; \
            scan tailor*; scanpapyrus*; scansnap*; scantailor*; silhouette studio*; silverfast*; \
            textbridge; vuescan*; windows fax and scan; windows scan; xerox print and scan*; \
            xerox smart start",
    ids: &["microsoft.windowsscan_*"],
    programs: &["printmanagement.msc", "wfs.exe"],
};
