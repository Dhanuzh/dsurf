// dsurf's own screens in other languages (Settings › Look and Feel). The
// most used words only: what is not listed here stays in English. Text is
// swapped after a page draws it, and only where the whole text matches; the
// user's own text (tab titles, notes, tasks, page names) is never touched.
"use strict";
(() => {
  const ORDER = ["ta", "hi", "es", "fr", "de"];
  // English | Tamil | Hindi | Spanish | French | German
  const WORDS = `
New tab|புதிய தாவல்|नया टैब|Nueva pestaña|Nouvel onglet|Neuer Tab
New window|புதிய சாளரம்|नई विंडो|Nueva ventana|Nouvelle fenêtre|Neues Fenster
New private window|புதிய தனிப்பட்ட சாளரம்|नई निजी विंडो|Nueva ventana privada|Nouvelle fenêtre privée|Neues privates Fenster
Close tab|தாவலை மூடு|टैब बंद करें|Cerrar pestaña|Fermer l'onglet|Tab schließen
Reopen closed tab|மூடிய தாவலை மீண்டும் திற|बंद टैब फिर खोलें|Reabrir pestaña cerrada|Rouvrir l'onglet fermé|Geschlossenen Tab öffnen
Duplicate tab|தாவலை நகலெடு|टैब की प्रति बनाएँ|Duplicar pestaña|Dupliquer l'onglet|Tab duplizieren
Reload tab|தாவலை மீண்டும் ஏற்று|टैब फिर लोड करें|Recargar pestaña|Recharger l'onglet|Tab neu laden
Mute other tabs|மற்ற தாவல்களை ஒலியடக்கு|दूसरे टैब म्यूट करें|Silenciar otras pestañas|Couper le son des autres onglets|Andere Tabs stummschalten
Search tabs|தாவல்களைத் தேடு|टैब खोजें|Buscar pestañas|Rechercher des onglets|Tabs suchen
Settings|அமைப்புகள்|सेटिंग्स|Ajustes|Paramètres|Einstellungen
Library|நூலகம்|लाइब्रेरी|Biblioteca|Bibliothèque|Bibliothek
History|வரலாறு|इतिहास|Historial|Historique|Verlauf
Show history|வரலாற்றைக் காட்டு|इतिहास दिखाएँ|Mostrar historial|Afficher l'historique|Verlauf anzeigen
Bookmarks|புத்தகக்குறிகள்|बुकमार्क|Marcadores|Favoris|Lesezeichen
Bookmark this page|இந்தப் பக்கத்தைக் குறி|इस पेज को बुकमार्क करें|Guardar esta página|Ajouter aux favoris|Diese Seite merken
Downloads|பதிவிறக்கங்கள்|डाउनलोड|Descargas|Téléchargements|Downloads
Saved tabs|சேமித்த தாவல்கள்|सहेजे गए टैब|Pestañas guardadas|Onglets enregistrés|Gespeicherte Tabs
Recently closed|சமீபத்தில் மூடியவை|हाल ही में बंद|Cerradas recientemente|Fermés récemment|Kürzlich geschlossen
Find in open tabs|திறந்த தாவல்களில் தேடு|खुले टैब में खोजें|Buscar en pestañas abiertas|Rechercher dans les onglets|In offenen Tabs suchen
Find in page|பக்கத்தில் தேடு|पेज में खोजें|Buscar en la página|Rechercher dans la page|Auf der Seite suchen
Find in page…|பக்கத்தில் தேடு…|पेज में खोजें…|Buscar en la página…|Rechercher dans la page…|Auf der Seite suchen…
Tasks|பணிகள்|कार्य|Tareas|Tâches|Aufgaben
Notes|குறிப்புகள்|नोट्स|Notas|Notes|Notizen
Calendar|நாட்காட்டி|कैलेंडर|Calendario|Calendrier|Kalender
Add calendar|நாட்காட்டியைச் சேர்|कैलेंडर जोड़ें|Añadir calendario|Ajouter un calendrier|Kalender hinzufügen
Your day|உங்கள் நாள்|आपका दिन|Tu día|Votre journée|Dein Tag
Focus|கவனம்|फ़ोकस|Concentración|Concentration|Fokus
Start page|தொடக்கப் பக்கம்|शुरुआती पेज|Página de inicio|Page d'accueil|Startseite
Today|இன்று|आज|Hoy|Aujourd'hui|Heute
Tomorrow|நாளை|कल|Mañana|Demain|Morgen
This week|இந்த வாரம்|इस सप्ताह|Esta semana|Cette semaine|Diese Woche
Frequent sites|அடிக்கடி செல்லும் தளங்கள்|अक्सर देखी साइटें|Sitios frecuentes|Sites fréquents|Häufige Seiten
Back|பின்|पीछे|Atrás|Retour|Zurück
Forward|முன்|आगे|Adelante|Suivant|Vorwärts
Reload|மீண்டும் ஏற்று|फिर लोड करें|Recargar|Recharger|Neu laden
Close|மூடு|बंद करें|Cerrar|Fermer|Schließen
Close window|சாளரத்தை மூடு|विंडो बंद करें|Cerrar ventana|Fermer la fenêtre|Fenster schließen
Minimize|சிறிதாக்கு|छोटा करें|Minimizar|Réduire|Minimieren
Maximize|பெரிதாக்கு|बड़ा करें|Maximizar|Agrandir|Maximieren
Menu|பட்டி|मेनू|Menú|Menu|Menü
Open|திற|खोलें|Abrir|Ouvrir|Öffnen
Save|சேமி|सहेजें|Guardar|Enregistrer|Speichern
Cancel|ரத்து செய்|रद्द करें|Cancelar|Annuler|Abbrechen
Delete|நீக்கு|हटाएँ|Eliminar|Supprimer|Löschen
Remove|அகற்று|हटाएँ|Quitar|Retirer|Entfernen
Rename|பெயர் மாற்று|नाम बदलें|Cambiar nombre|Renommer|Umbenennen
Copy|நகலெடு|कॉपी करें|Copiar|Copier|Kopieren
Copy link|இணைப்பை நகலெடு|लिंक कॉपी करें|Copiar enlace|Copier le lien|Link kopieren
Add|சேர்|जोड़ें|Añadir|Ajouter|Hinzufügen
Done|முடிந்தது|हो गया|Hecho|Terminé|Fertig
Reset|மீட்டமை|रीसेट करें|Restablecer|Réinitialiser|Zurücksetzen
Allow|அனுமதி|अनुमति दें|Permitir|Autoriser|Erlauben
Always|எப்போதும்|हमेशा|Siempre|Toujours|Immer
Never|ஒருபோதும் இல்லை|कभी नहीं|Nunca|Jamais|Nie
Not now|இப்போது வேண்டாம்|अभी नहीं|Ahora no|Pas maintenant|Nicht jetzt
Join|சேர்|जुड़ें|Unirse|Rejoindre|Teilnehmen
Mute|ஒலியடக்கு|म्यूट करें|Silenciar|Couper le son|Stummschalten
Unmute|ஒலியை இயக்கு|अनम्यूट करें|Activar sonido|Rétablir le son|Ton einschalten
Sound|ஒலி|ध्वनि|Sonido|Son|Ton
Share|பகிர்|साझा करें|Compartir|Partager|Teilen
Share page|பக்கத்தைப் பகிர்|पेज साझा करें|Compartir página|Partager la page|Seite teilen
Print…|அச்சிடு…|प्रिंट करें…|Imprimir…|Imprimer…|Drucken…
Read later|பிறகு படி|बाद में पढ़ें|Leer más tarde|Lire plus tard|Später lesen
Reader view|வாசிப்புக் காட்சி|रीडर व्यू|Vista de lectura|Mode lecture|Leseansicht
Split view|பிளவுக் காட்சி|स्प्लिट व्यू|Vista dividida|Vue partagée|Geteilte Ansicht
Side by side|அருகருகே|साथ-साथ|Lado a lado|Côte à côte|Nebeneinander
Stacked|மேலும் கீழும்|ऊपर-नीचे|Apiladas|Superposés|Übereinander
More|மேலும்|और|Más|Plus|Mehr
New space|புதிய இடம்|नया स्पेस|Nuevo espacio|Nouvel espace|Neuer Bereich
Spaces|இடங்கள்|स्पेस|Espacios|Espaces|Bereiche
General|பொது|सामान्य|General|Général|Allgemein
Look and Feel|தோற்றம்|रूप-रंग|Apariencia|Apparence|Aussehen
Tab Management|தாவல் மேலாண்மை|टैब प्रबंधन|Gestión de pestañas|Gestion des onglets|Tab-Verwaltung
Open Tabs|திறந்த தாவல்கள்|खुले टैब|Pestañas abiertas|Onglets ouverts|Offene Tabs
Search|தேடல்|खोज|Búsqueda|Recherche|Suche
Startup & Downloads|தொடக்கம் & பதிவிறக்கங்கள்|शुरुआत और डाउनलोड|Inicio y descargas|Démarrage et téléchargements|Start & Downloads
Privacy & Shields|தனியுரிமை & பாதுகாப்பு|गोपनीयता और सुरक्षा|Privacidad y protección|Confidentialité et protection|Datenschutz & Schutz
Privacy and data|தனியுரிமையும் தரவும்|गोपनीयता और डेटा|Privacidad y datos|Confidentialité et données|Datenschutz und Daten
Safe browsing|பாதுகாப்பான உலாவல்|सुरक्षित ब्राउज़िंग|Navegación segura|Navigation sécurisée|Sicheres Surfen
Passwords|கடவுச்சொற்கள்|पासवर्ड|Contraseñas|Mots de passe|Passwörter
Your Details|உங்கள் விவரங்கள்|आपका विवरण|Tus datos|Vos coordonnées|Deine Angaben
Profiles|சுயவிவரங்கள்|प्रोफ़ाइल|Perfiles|Profils|Profile
Sync|ஒத்திசைவு|सिंक|Sincronización|Synchronisation|Synchronisierung
Import Data|தரவை இறக்குமதி செய்|डेटा आयात करें|Importar datos|Importer des données|Daten importieren
Extensions|நீட்டிப்புகள்|एक्सटेंशन|Extensiones|Extensions|Erweiterungen
Keyboard Shortcuts|விசைப்பலகை குறுக்குவழிகள்|कीबोर्ड शॉर्टकट|Atajos de teclado|Raccourcis clavier|Tastenkürzel
Advanced|மேம்பட்டவை|उन्नत|Avanzado|Avancé|Erweitert
About dsurf|dsurf பற்றி|dsurf के बारे में|Acerca de dsurf|À propos de dsurf|Über dsurf
Language|மொழி|भाषा|Idioma|Langue|Sprache
Theme|தீம்|थीम|Tema|Thème|Design
Layout|தளவமைப்பு|लेआउट|Diseño|Disposition|Anordnung
Sidebar width|பக்கப்பட்டி அகலம்|साइडबार की चौड़ाई|Ancho de la barra lateral|Largeur de la barre latérale|Breite der Seitenleiste
Interface text size|இடைமுக எழுத்து அளவு|इंटरफ़ेस टेक्स्ट का आकार|Tamaño del texto|Taille du texte|Textgröße
Go back|திரும்பிச் செல்|वापस जाएँ|Volver|Revenir|Zurückgehen
Open anyway|எப்படியும் திற|फिर भी खोलें|Abrir de todos modos|Ouvrir quand même|Trotzdem öffnen
This site is reported as dangerous|இந்தத் தளம் ஆபத்தானது எனப் புகாரளிக்கப்பட்டுள்ளது|इस साइट को ख़तरनाक बताया गया है|Este sitio está denunciado como peligroso|Ce site est signalé comme dangereux|Diese Seite ist als gefährlich gemeldet
`;
  const maps = {};
  function words(lang) {
    if (maps[lang]) return maps[lang];
    const at = ORDER.indexOf(lang) + 1, m = new Map();
    if (at) for (const l of WORDS.trim().split("\n")) { const p = l.split("|"); if (p.length === ORDER.length + 1) m.set(p[0], p[at]); }
    return (maps[lang] = m);
  }
  // The user's own text, or a page's.
  const OWN = ".tab, .entry, .hit, .task, .media-card, .bm, .item .text, .reading, .md, #domain, #ws-name, .swatch, [contenteditable], .dv-tab, textarea, title, script, style, [data-own]";
  const ATTRS = ["title", "placeholder", "aria-label"];
  let lang = "", seen = null;
  function text(n) {
    const raw = n.data, t = raw.trim(), to = t && t.length < 60 && words(lang).get(t);
    if (to && !n.parentElement?.closest(OWN)) n.data = raw.replace(t, () => to);
  }
  function element(e) {
    for (const a of ATTRS) {
      const v = e.getAttribute(a);
      if (!v) continue;
      // "Back (Alt+Left)": the keys stay.
      const m = /^(.*?)( \([^)]*\))?$/.exec(v), to = m && words(lang).get(m[1]);
      if (to && !e.closest(OWN)) e.setAttribute(a, to + (m[2] || ""));
    }
  }
  function all(root) {
    if (root.nodeType === 3) { text(root); return; }
    if (root.nodeType !== 1) return;
    element(root);
    const w = document.createTreeWalker(root, NodeFilter.SHOW_TEXT | NodeFilter.SHOW_ELEMENT);
    while (w.nextNode()) if (w.currentNode.nodeType === 3) text(w.currentNode); else element(w.currentNode);
  }
  window.dsurfLang = (to) => {
    to = to || "";
    if (to === lang) return;
    // Back to English, or from one language to another: draw anew.
    if (lang) { location.reload(); return; }
    if (!ORDER.includes(to)) return;
    lang = to;
    document.documentElement.lang = to;
    all(document.documentElement);
    seen = new MutationObserver((list) => {
      for (const m of list) {
        if (m.type === "characterData") text(m.target);
        else if (m.type === "attributes") element(m.target);
        else for (const n of m.addedNodes) all(n);
      }
    });
    seen.observe(document.documentElement, { subtree: true, childList: true, characterData: true, attributes: true, attributeFilter: ATTRS });
  };
})();
