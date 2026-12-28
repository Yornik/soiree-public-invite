(() => {
  "use strict";

  const DIETARY_TAGS = [
    "vegetarian",
    "vegan",
    "halal",
    "gluten-free",
    "dairy-free",
    "nut-allergy",
    "alcohol-free",
  ];

  const I18N = {
    en: {
      skipToRsvp: "Skip to RSVP",
      loading: "Loading...",
      statusOpen: "RSVP OPEN",
      statusClosed: "RSVP CLOSED",
      themeToggle: "Ink",
      jumpRsvp: "RSVP",
      labelDate: "Date",
      addCalendar: "Add to calendar (.ics)",
      labelVenue: "Location",
      openInMaps: "Open in maps",
      openStreetMap: "OpenStreetMap",
      venueMapKicker: "VENUE MAP",
      labelDressCode: "Attire",
      labelDeadline: "Reply by",
      labelGifts: "Gifts",
      labelContact: "Questions",
      detailsRedacted: "Venue address and schedule appear once you open your personal invitation below.",
      headingProgramme: "Order of the Day",
      headingFaq: "Practical Notes",
      rsvpKicker: "REPLY REGISTER",
      headingRsvp: "Respond to Your Invitation",
      tabRespond: "New reply",
      tabEdit: "Edit existing reply",
      rsvpClosedBanner: "The RSVP deadline has passed. You can still verify your email to view your recorded reply.",
      lookupTitle: "Open your household card",
      lookupHelp: "Enter the invite code printed on your invitation, or open the personal link sent to you.",
      labelInviteCode: "Invite code",
      btnOpenInvite: "Open invitation",
      lockedKicker: "REPLY ON FILE",
      lockedCopy: "This household has already replied (recorded under {email}). Request a 6-digit email code to view or update your response.",
      btnRequestEditCode: "Send 6-digit edit code",
      btnDifferentCode: "Different code",
      partyKicker: "HOUSEHOLD REPLY",
      editModeKicker: "VERIFIED EDIT SESSION",
      btnSignOut: "Sign out",
      labelPartyName: "Household or party name",
      legendGuests: "Guests in your party",
      guestLimitHint: "Up to {max} guests",
      btnAddGuest: "+ Add guest",
      labelEmail: "Email address",
      hintEmail: "Used for your confirmation and 6-digit edit codes. No password needed.",
      labelEmailLang: "Email language",
      labelSong: "Song request (optional)",
      labelNote: "Note for the couple (optional)",
      btnSubmitRsvp: "Confirm RSVP",
      btnUpdateRsvp: "Save updated reply",
      receiptKicker: "REPLY RECORDED",
      receiptUpdatedKicker: "REPLY UPDATED",
      receiptHeading: "Thank you, {label}",
      receiptEmailSent: "A confirmation has been emailed to {email}.",
      receiptEmailStored: "Recorded under {email}.",
      colGuest: "Guest",
      colStatus: "Status",
      colDietary: "Dietary",
      btnPrint: "Print receipt",
      btnEditLater: "Edit reply via email code",
      otpStep1Title: "Send a 6-digit code",
      otpStep1Help: "Enter the email address you used when you replied. No password or passkey is needed.",
      btnSendCode: "Send 6-digit code",
      otpStep2Title: "Enter your code",
      otpStep2Help: "Codes expire after 10 minutes and work once.",
      labelOtpCode: "6-digit verification code",
      btnVerifyCode: "Verify & open reply",
      emailDisabledNote: "Email verification is not enabled on this server. Contact the organizers to change your reply.",
      colophonNote: "No tracking scripts · No third-party cookies · Passwordless email RSVP",
      guestNameLabel: "Full name",
      guestStatusLabel: "Attendance",
      attending: "Attending",
      declined: "Unable to attend",
      dietaryNotesPlaceholder: "Allergies or extra notes (optional)",
      removeGuest: "Remove",
      openInviteHeading: "Submit your reply",
      none: "None",
      dateTba: "Date to be announced",
      rsvpOpenLabel: "Open",
      otpSent: "If we have a reply for that email address, a 6-digit code is on its way.",
      dietLabels: {
        vegetarian: "Vegetarian",
        vegan: "Vegan",
        halal: "Halal",
        "gluten-free": "Gluten-free",
        "dairy-free": "Dairy-free",
        "nut-allergy": "Nut allergy",
        "alcohol-free": "Alcohol-free",
      },
    },
    nl: {
      skipToRsvp: "Ga naar RSVP",
      loading: "Laden...",
      statusOpen: "RSVP OPEN",
      statusClosed: "RSVP GESLOTEN",
      themeToggle: "Inkt",
      jumpRsvp: "RSVP",
      labelDate: "Datum",
      addCalendar: "Zet in agenda (.ics)",
      labelVenue: "Locatie",
      openInMaps: "Open in kaarten",
      openStreetMap: "OpenStreetMap",
      venueMapKicker: "LOCATIEKAART",
      labelDressCode: "Kleding",
      labelDeadline: "Reageer voor",
      labelGifts: "Cadeaus",
      labelContact: "Vragen",
      detailsRedacted: "Adres en dagprogramma verschijnen zodra je je persoonlijke uitnodiging hieronder opent.",
      headingProgramme: "Dagprogramma",
      headingFaq: "Praktische informatie",
      rsvpKicker: "ANTWOORDREGISTER",
      headingRsvp: "Reageer op je uitnodiging",
      tabRespond: "Nieuwe reactie",
      tabEdit: "Reactie aanpassen",
      rsvpClosedBanner: "De RSVP-deadline is verstreken. Je kunt nog steeds je e-mailadres verifiëren om je reactie te bekijken.",
      lookupTitle: "Open je huishoudkaart",
      lookupHelp: "Vul de uitnodigingscode van je kaart in, of open de persoonlijke link die je hebt ontvangen.",
      labelInviteCode: "Uitnodigingscode",
      btnOpenInvite: "Open uitnodiging",
      lockedKicker: "REACTIE BEKEND",
      lockedCopy: "Dit huishouden heeft al gereageerd (geregistreerd onder {email}). Vraag een 6-cijferige e-mailcode aan om je reactie te bekijken of aan te passen.",
      btnRequestEditCode: "Stuur 6-cijferige code",
      btnDifferentCode: "Andere code",
      partyKicker: "REACTIE HUISHOUDEN",
      editModeKicker: "GEVERIFIEERDE SESSIE",
      btnSignOut: "Uitloggen",
      labelPartyName: "Naam huishouden of gezelschap",
      legendGuests: "Gasten in je gezelschap",
      guestLimitHint: "Maximaal {max} gasten",
      btnAddGuest: "+ Gast toevoegen",
      labelEmail: "E-mailadres",
      hintEmail: "Gebruikt voor je bevestiging en 6-cijferige wijzigingscodes. Geen wachtwoord nodig.",
      labelEmailLang: "Taal voor e-mails",
      labelSong: "Verzoeknummer (optioneel)",
      labelNote: "Bericht voor het bruidspaar (optioneel)",
      btnSubmitRsvp: "Bevestig RSVP",
      btnUpdateRsvp: "Wijzigingen opslaan",
      receiptKicker: "RSVP ONTVANGEN",
      receiptUpdatedKicker: "RSVP BIJGEWERKT",
      receiptHeading: "Bedankt, {label}",
      receiptEmailSent: "Een bevestiging is verzonden naar {email}.",
      receiptEmailStored: "Vastgelegd onder {email}.",
      colGuest: "Gast",
      colStatus: "Status",
      colDietary: "Dieet",
      btnPrint: "Bewijs afdrukken",
      btnEditLater: "Later aanpassen via e-mailcode",
      otpStep1Title: "Stuur een 6-cijferige code",
      otpStep1Help: "Vul het e-mailadres in waarmee je hebt gereageerd. Geen wachtwoord of passkey nodig.",
      btnSendCode: "Stuur 6-cijferige code",
      otpStep2Title: "Vul je code in",
      otpStep2Help: "Codes zijn 10 minuten geldig en eenmalig te gebruiken.",
      labelOtpCode: "6-cijferige verificatiecode",
      btnVerifyCode: "Verifieer & open reactie",
      emailDisabledNote: "E-mailverificatie staat niet aan op deze server. Neem contact op met de organisatoren om iets te wijzigen.",
      colophonNote: "Geen trackers · Geen cookies van derden · Wachtwoordloze e-mail-RSVP",
      guestNameLabel: "Volledige naam",
      guestStatusLabel: "Aanwezigheid",
      attending: "Aanwezig",
      declined: "Kan niet komen",
      dietaryNotesPlaceholder: "Allergieën of extra wensen (optioneel)",
      removeGuest: "Verwijder",
      openInviteHeading: "Geef je reactie door",
      none: "Geen",
      dateTba: "Datum volgt",
      rsvpOpenLabel: "Open",
      otpSent: "Als we een reactie voor dat e-mailadres hebben, is er een 6-cijferige code onderweg.",
      dietLabels: {
        vegetarian: "Vegetarisch",
        vegan: "Veganistisch",
        halal: "Halal",
        "gluten-free": "Glutenvrij",
        "dairy-free": "Lactosevrij",
        "nut-allergy": "Notenallergie",
        "alcohol-free": "Alcoholvrij",
      },
    },
    id: {
      skipToRsvp: "Lompat ke RSVP",
      loading: "Memuat...",
      statusOpen: "RSVP DIBUKA",
      statusClosed: "RSVP DITUTUP",
      themeToggle: "Tinta",
      jumpRsvp: "RSVP",
      labelDate: "Tanggal",
      addCalendar: "Tambah ke kalender (.ics)",
      labelVenue: "Lokasi",
      openInMaps: "Buka di peta",
      openStreetMap: "OpenStreetMap",
      venueMapKicker: "PETA LOKASI",
      labelDressCode: "Busana",
      labelDeadline: "Balas sebelum",
      labelGifts: "Hadiah",
      labelContact: "Pertanyaan",
      detailsRedacted: "Alamat lokasi dan susunan acara muncul setelah Anda membuka undangan pribadi di bawah.",
      headingProgramme: "Susunan Acara",
      headingFaq: "Informasi Praktis",
      rsvpKicker: "BUKU BALASAN",
      headingRsvp: "Balas Undangan Anda",
      tabRespond: "Balasan baru",
      tabEdit: "Ubah balasan",
      rsvpClosedBanner: "Batas waktu RSVP telah lewat. Anda tetap dapat memverifikasi email untuk melihat balasan Anda.",
      lookupTitle: "Buka kartu undangan Anda",
      lookupHelp: "Masukkan kode undangan yang tertera di kartu Anda, atau buka tautan pribadi yang dikirimkan.",
      labelInviteCode: "Kode undangan",
      btnOpenInvite: "Buka undangan",
      lockedKicker: "BALASAN TERCATAT",
      lockedCopy: "Undangan ini sudah dibalas (tercatat dengan {email}). Minta kode 6 digit ke email tersebut untuk melihat atau mengubah balasan Anda.",
      btnRequestEditCode: "Kirim kode ubah 6 digit",
      btnDifferentCode: "Gunakan kode lain",
      partyKicker: "BALASAN TAMU",
      editModeKicker: "SESI UBAH TERVERIFIKASI",
      btnSignOut: "Keluar",
      labelPartyName: "Nama keluarga atau rombongan",
      legendGuests: "Tamu dalam rombongan Anda",
      guestLimitHint: "Maksimal {max} tamu",
      btnAddGuest: "+ Tambah tamu",
      labelEmail: "Alamat email",
      hintEmail: "Digunakan untuk konfirmasi dan kode ubah 6 digit. Tanpa kata sandi.",
      labelEmailLang: "Bahasa email",
      labelSong: "Permintaan lagu (opsional)",
      labelNote: "Pesan untuk pasangan (opsional)",
      btnSubmitRsvp: "Konfirmasi RSVP",
      btnUpdateRsvp: "Simpan perubahan",
      receiptKicker: "RSVP DITERIMA",
      receiptUpdatedKicker: "RSVP DIPERBARUI",
      receiptHeading: "Terima kasih, {label}",
      receiptEmailSent: "Konfirmasi telah dikirim ke {email}.",
      receiptEmailStored: "Tercatat dengan {email}.",
      colGuest: "Tamu",
      colStatus: "Status",
      colDietary: "Pola makan",
      btnPrint: "Cetak bukti",
      btnEditLater: "Ubah nanti dengan kode email",
      otpStep1Title: "Kirim kode 6 digit",
      otpStep1Help: "Masukkan alamat email yang Anda gunakan saat membalas. Tanpa kata sandi atau passkey.",
      btnSendCode: "Kirim kode 6 digit",
      otpStep2Title: "Masukkan kode Anda",
      otpStep2Help: "Kode berlaku selama 10 menit dan hanya bisa dipakai sekali.",
      labelOtpCode: "Kode verifikasi 6 digit",
      btnVerifyCode: "Verifikasi & buka balasan",
      emailDisabledNote: "Verifikasi email belum aktif di server ini. Hubungi penyelenggara untuk mengubah balasan Anda.",
      colophonNote: "Tanpa pelacak · Tanpa cookie pihak ketiga · RSVP email tanpa kata sandi",
      guestNameLabel: "Nama lengkap",
      guestStatusLabel: "Kehadiran",
      attending: "Hadir",
      declined: "Tidak dapat hadir",
      dietaryNotesPlaceholder: "Alergi atau catatan tambahan (opsional)",
      removeGuest: "Hapus",
      openInviteHeading: "Kirim balasan Anda",
      none: "Tidak ada",
      dateTba: "Tanggal menyusul",
      rsvpOpenLabel: "Terbuka",
      otpSent: "Jika ada balasan untuk alamat email tersebut, kode 6 digit sedang dikirim.",
      dietLabels: {
        vegetarian: "Vegetarian",
        vegan: "Vegan",
        halal: "Halal",
        "gluten-free": "Bebas gluten",
        "dairy-free": "Bebas susu",
        "nut-allergy": "Alergi kacang",
        "alcohol-free": "Tanpa alkohol",
      },
    },
  };

  const state = {
    lang: "en",
    event: null,
    capabilities: null,
    inviteToken: null,
    inviteCode: null,
    editSession: false,
    maxGuests: 6,
    guests: [],
    lockedInfo: null,
    receipt: null,
    activeTab: "respond",
  };

  const $ = (id) => document.getElementById(id);

  function t(key, vars) {
    const dict = I18N[state.lang] || I18N.en;
    let text = dict[key] || I18N.en[key] || key;
    if (vars) {
      for (const [k, v] of Object.entries(vars)) {
        text = text.replaceAll(`{${k}}`, String(v));
      }
    }
    return text;
  }

  function dietLabel(tag) {
    const dict = (I18N[state.lang] && I18N[state.lang].dietLabels) || I18N.en.dietLabels;
    return dict[tag] || tag;
  }

  function setLanguage(lang) {
    if (!I18N[lang]) return;
    state.lang = lang;
    document.documentElement.lang = lang;
    for (const btn of document.querySelectorAll(".lang-btn")) {
      btn.setAttribute("aria-pressed", btn.dataset.lang === lang ? "true" : "false");
    }
    for (const el of document.querySelectorAll("[data-i18n]")) {
      el.textContent = t(el.dataset.i18n);
    }
    if (state.capabilities) {
      renderCapabilities();
    }
    if (state.event) {
      renderEvent(state.event);
    }
    if (state.lockedInfo) {
      renderLockedPanel();
    }
    if (!($("rsvp-form").hidden)) {
      renderGuestRows();
      $("rsvp-submit").textContent = state.editSession ? t("btnUpdateRsvp") : t("btnSubmitRsvp");
      $("form-mode-kicker").textContent = state.editSession ? t("editModeKicker") : t("partyKicker");
      $("guest-limit-hint").textContent = t("guestLimitHint", { max: state.maxGuests });
    }
    if (state.receipt) {
      renderReceipt(state.receipt);
    }
  }

  function showGlobalError(msg) {
    const el = $("global-error");
    if (!msg) {
      el.hidden = true;
      el.textContent = "";
      return;
    }
    el.textContent = msg;
    el.hidden = false;
  }

  function setFieldError(id, msg) {
    const el = $(id);
    if (!msg) {
      el.hidden = true;
      el.textContent = "";
      return;
    }
    el.textContent = msg;
    el.hidden = false;
  }

  async function apiJson(url, options) {
    const resp = await fetch(url, {
      credentials: "same-origin",
      headers: { "Content-Type": "application/json", Accept: "application/json" },
      ...options,
    });
    if (resp.status === 204) {
      return null;
    }
    let data = null;
    try {
      data = await resp.json();
    } catch {
      data = null;
    }
    if (!resp.ok) {
      const message = (data && (data.error || data.message)) || `Request failed (${resp.status})`;
      const err = new Error(message);
      err.status = resp.status;
      err.code = data && data.code;
      throw err;
    }
    return data;
  }

  function renderEvent(doc) {
    state.event = doc;
    const s = doc.settings;

    document.title = s.title || "Invitation";
    $("edition-label").textContent = s.edition_label || "INVITATION";
    $("event-title").textContent = s.title || "The Celebration";
    $("event-subtitle").textContent = s.subtitle || "";
    $("event-subtitle").hidden = !s.subtitle;
    $("colophon-title").textContent = s.title || "Invitation";

    const storyWrap = $("event-story");
    storyWrap.replaceChildren();
    const paragraphs = (s.story || "")
      .split(/\n{2,}/)
      .map((p) => p.trim())
      .filter(Boolean);
    for (const para of paragraphs) {
      const p = document.createElement("p");
      p.textContent = para;
      storyWrap.appendChild(p);
    }

    $("detail-date").textContent = s.date_display || s.event_date || t("dateTba");
    const hasDate = Boolean(s.event_date && s.event_date.trim());
    const canIcs = hasDate && !(state.capabilities && state.capabilities.details_redacted);
    $("ics-link").hidden = !canIcs;
    $("receipt-ics").hidden = !canIcs;

    $("detail-venue-name").textContent = s.venue_name || "";
    const addrParts = [s.venue_address, s.venue_city].filter((v) => v && v.trim());
    const addrText = addrParts.join(", ");
    $("detail-venue-address").textContent = addrText;
    $("detail-venue-address").hidden = addrParts.length === 0;
    $("detail-venue-notes").textContent = s.venue_notes || "";
    $("detail-venue-notes").hidden = !s.venue_notes;

    const mapLinks = $("venue-map-links");
    const canMap = addrParts.length > 0 && !(state.capabilities && state.capabilities.details_redacted);
    if (canMap) {
      const mapsHref = buildMapsHref(addrText);
      const osmSearchHref = `https://www.openstreetmap.org/search?query=${encodeURIComponent(addrText)}`;
      applyMapLink($("venue-map-link"), mapsHref, !isMobilePlatform());
      $("venue-osm-link").href = osmSearchHref;
      loadVenueMap(s.venue_name || "", addrText, mapsHref, osmSearchHref);
    } else {
      resetVenueMap();
    }
    mapLinks.hidden = !canMap;

    $("detail-dress-code").textContent = s.dress_code || "";
    $("row-dress-code").hidden = !s.dress_code;

    $("detail-deadline").textContent = s.rsvp_deadline || t("rsvpOpenLabel");
    $("detail-gift").textContent = s.gift_note || "";
    $("row-gift").hidden = !s.gift_note;

    if (s.contact_email) {
      $("detail-contact").textContent = s.contact_email;
      $("detail-contact").href = `mailto:${s.contact_email}`;
      $("row-contact").hidden = false;
    } else {
      $("row-contact").hidden = true;
    }

    const sched = doc.schedule || [];
    const faq = doc.faq || [];
    const hasEditorial = sched.length > 0 || faq.length > 0;
    $("editorial-divider").hidden = !hasEditorial;
    $("editorial-section").hidden = !hasEditorial;

    const schedList = $("schedule-list");
    schedList.replaceChildren();
    $("programme-block").hidden = sched.length === 0;
    for (const item of sched) {
      const li = document.createElement("li");
      li.className = "timetable-item";

      const timeEl = document.createElement("div");
      timeEl.className = "timetable-time";
      timeEl.textContent = item.time_label || "";

      const bodyEl = document.createElement("div");
      const h3 = document.createElement("h3");
      h3.className = "timetable-title";
      h3.textContent = item.title;
      bodyEl.appendChild(h3);

      if (item.description) {
        const desc = document.createElement("p");
        desc.className = "timetable-desc";
        desc.textContent = item.description;
        bodyEl.appendChild(desc);
      }
      if (item.location) {
        const loc = document.createElement("p");
        loc.className = "timetable-loc";
        loc.textContent = item.location;
        bodyEl.appendChild(loc);
      }

      li.appendChild(timeEl);
      li.appendChild(bodyEl);
      schedList.appendChild(li);
    }

    const faqList = $("faq-list");
    faqList.replaceChildren();
    $("faq-block").hidden = faq.length === 0;
    for (const item of faq) {
      const details = document.createElement("details");
      details.className = "faq-item";
      const summary = document.createElement("summary");
      summary.textContent = item.question;
      const answer = document.createElement("p");
      answer.className = "faq-answer";
      answer.textContent = item.answer;
      details.appendChild(summary);
      details.appendChild(answer);
      faqList.appendChild(details);
    }
  }

  function renderCapabilities() {
    const cap = state.capabilities;
    if (!cap) return;
    $("rsvp-status-badge").textContent = cap.rsvp_open ? t("statusOpen") : t("statusClosed");
    $("rsvp-closed-banner").hidden = cap.rsvp_open;
    $("redacted-note").hidden = !cap.details_redacted;
    $("otp-disabled-note").hidden = cap.email_enabled;
    $("otp-request-btn").disabled = !cap.email_enabled;
    $("otp-verify-btn").disabled = !cap.email_enabled;
  }

  function switchTab(mode) {
    state.activeTab = mode;
    const isRespond = mode === "respond";
    $("tab-respond").setAttribute("aria-selected", isRespond ? "true" : "false");
    $("tab-edit").setAttribute("aria-selected", isRespond ? "false" : "true");
    $("panel-respond").hidden = !isRespond;
    $("panel-edit").hidden = isRespond;
  }

  function showRespondSubpanel(which) {
    $("lookup-form").hidden = which !== "lookup";
    $("already-responded-box").hidden = which !== "locked";
    $("rsvp-form").hidden = which !== "form";
    $("receipt-box").hidden = which !== "receipt";
  }

  function renderLockedPanel() {
    const info = state.lockedInfo;
    if (!info) return;
    $("locked-household-title").textContent = info.label;
    $("locked-household-copy").textContent = t("lockedCopy", {
      email: info.masked_email || "your email",
    });
    $("locked-send-otp").hidden = !(state.capabilities && state.capabilities.email_enabled);
  }

  function renderGuestRows() {
    const container = $("guest-rows");
    container.replaceChildren();

    state.guests.forEach((guest, index) => {
      const card = document.createElement("div");
      card.className = "guest-card";

      const top = document.createElement("div");
      top.className = "guest-card-top";

      const nameField = document.createElement("label");
      nameField.className = "field";
      const nameLbl = document.createElement("span");
      nameLbl.className = "field-label";
      nameLbl.textContent = t("guestNameLabel");
      const nameInput = document.createElement("input");
      nameInput.type = "text";
      nameInput.required = true;
      nameInput.maxLength = 120;
      nameInput.value = guest.name || "";
      nameInput.addEventListener("input", () => {
        state.guests[index].name = nameInput.value;
      });
      nameField.appendChild(nameLbl);
      nameField.appendChild(nameInput);

      const statusWrap = document.createElement("div");
      statusWrap.className = "field";
      const statusLbl = document.createElement("span");
      statusLbl.className = "field-label";
      statusLbl.textContent = t("guestStatusLabel");
      const toggle = document.createElement("div");
      toggle.className = "status-toggle";
      toggle.setAttribute("role", "group");
      toggle.setAttribute("aria-label", t("guestStatusLabel"));

      for (const st of ["attending", "declined"]) {
        const btn = document.createElement("button");
        btn.type = "button";
        btn.className = "status-btn";
        btn.dataset.status = st;
        btn.setAttribute("aria-pressed", guest.status === st ? "true" : "false");
        btn.textContent = t(st);
        btn.addEventListener("click", () => {
          state.guests[index].status = st;
          renderGuestRows();
        });
        toggle.appendChild(btn);
      }

      statusWrap.appendChild(statusLbl);
      statusWrap.appendChild(toggle);
      top.appendChild(nameField);
      top.appendChild(statusWrap);

      if (state.guests.length > 1) {
        const rmBtn = document.createElement("button");
        rmBtn.type = "button";
        rmBtn.className = "btn btn-ghost guest-remove";
        rmBtn.textContent = t("removeGuest");
        rmBtn.addEventListener("click", () => {
          state.guests.splice(index, 1);
          renderGuestRows();
        });
        top.appendChild(rmBtn);
      }

      card.appendChild(top);

      if (guest.status !== "declined") {
        const dietRow = document.createElement("div");
        dietRow.className = "dietary-row";

        const tagsWrap = document.createElement("div");
        tagsWrap.className = "dietary-tags";
        for (const tag of DIETARY_TAGS) {
          const chip = document.createElement("label");
          chip.className = "diet-chip";
          const cb = document.createElement("input");
          cb.type = "checkbox";
          cb.checked = Array.isArray(guest.dietary_tags) && guest.dietary_tags.includes(tag);
          cb.addEventListener("change", () => {
            const set = new Set(state.guests[index].dietary_tags || []);
            if (cb.checked) {
              set.add(tag);
            } else {
              set.delete(tag);
            }
            state.guests[index].dietary_tags = Array.from(set);
          });
          const span = document.createElement("span");
          span.textContent = dietLabel(tag);
          chip.appendChild(cb);
          chip.appendChild(span);
          tagsWrap.appendChild(chip);
        }

        const noteInput = document.createElement("input");
        noteInput.type = "text";
        noteInput.maxLength = 300;
        noteInput.placeholder = t("dietaryNotesPlaceholder");
        noteInput.value = guest.dietary_notes || "";
        noteInput.addEventListener("input", () => {
          state.guests[index].dietary_notes = noteInput.value;
        });

        dietRow.appendChild(tagsWrap);
        dietRow.appendChild(noteInput);
        card.appendChild(dietRow);
      }

      container.appendChild(card);
    });

    const canAdd = state.guests.length < state.maxGuests;
    $("add-guest-btn").hidden = !canAdd;
    $("guest-limit-hint").textContent = t("guestLimitHint", { max: state.maxGuests });
  }

  function openFormForHousehold(opts) {
    state.editSession = Boolean(opts.editSession);
    state.maxGuests = Math.max(1, opts.maxGuests || 6);
    state.guests = (opts.guests && opts.guests.length > 0
      ? opts.guests
      : [{ name: "", status: "attending", dietary_tags: [], dietary_notes: "" }]
    ).map((g) => ({
      id: g.id || null,
      name: g.name || "",
      status: g.status === "declined" ? "declined" : "attending",
      dietary_tags: Array.isArray(g.dietary_tags) ? [...g.dietary_tags] : [],
      dietary_notes: g.dietary_notes || "",
    }));

    $("form-mode-kicker").textContent = state.editSession ? t("editModeKicker") : t("partyKicker");
    $("party-title").textContent = opts.label || t("openInviteHeading");
    $("party-greeting").textContent = opts.greeting || "";
    $("party-greeting").hidden = !opts.greeting;

    if (opts.greeting) {
      $("personal-greeting").textContent = opts.greeting;
      $("personal-greeting").hidden = false;
    }

    $("open-label-row").hidden = !opts.openSignup;
    $("rsvp-household-label").value = opts.label || "";
    $("rsvp-email").value = opts.email || "";
    $("rsvp-email").readOnly = state.editSession;
    $("rsvp-lang").value = opts.language || state.lang;
    $("rsvp-song").value = opts.songRequest || "";
    $("rsvp-message").value = opts.message || "";

    $("btn-sign-out").hidden = !state.editSession;
    $("btn-change-invite").hidden = state.editSession || Boolean(opts.openSignup);

    const closed = state.capabilities && !state.capabilities.rsvp_open;
    $("rsvp-submit").disabled = Boolean(closed);
    $("rsvp-submit").textContent = state.editSession ? t("btnUpdateRsvp") : t("btnSubmitRsvp");
    setFieldError("rsvp-error", "");

    renderGuestRows();
    switchTab("respond");
    showRespondSubpanel("form");
  }

  function renderReceipt(receipt) {
    state.receipt = receipt;
    $("receipt-status-label").textContent =
      receipt.status === "updated" ? t("receiptUpdatedKicker") : t("receiptKicker");
    $("receipt-heading").textContent = t("receiptHeading", { label: receipt.label });
    $("receipt-email-note").textContent = receipt.email_sent
      ? t("receiptEmailSent", { email: receipt.masked_email })
      : t("receiptEmailStored", { email: receipt.masked_email });

    const tbody = $("receipt-guests");
    tbody.replaceChildren();
    for (const g of receipt.guests || []) {
      const tr = document.createElement("tr");
      const tdName = document.createElement("td");
      tdName.textContent = g.name;
      const tdStatus = document.createElement("td");
      tdStatus.textContent = g.status === "attending" ? t("attending") : t("declined");
      const tdDiet = document.createElement("td");
      const parts = (g.dietary_tags || []).map(dietLabel);
      if (g.dietary_notes) parts.push(g.dietary_notes);
      tdDiet.textContent = parts.length > 0 ? parts.join(", ") : t("none");
      tr.appendChild(tdName);
      tr.appendChild(tdStatus);
      tr.appendChild(tdDiet);
      tbody.appendChild(tr);
    }

    switchTab("respond");
    showRespondSubpanel("receipt");
  }

  async function lookupByCodeOrToken(payload) {
    setFieldError("lookup-error", "");
    const res = await apiJson("/api/v1/invite/lookup", {
      method: "POST",
      body: JSON.stringify(payload),
    });

    if (res.event) {
      if (state.capabilities) {
        state.capabilities.details_redacted = false;
      }
      renderCapabilities();
      renderEvent(res.event);
    }

    if (res.language && I18N[res.language]) {
      setLanguage(res.language);
    }

    if (res.already_responded) {
      state.lockedInfo = res;
      renderLockedPanel();
      switchTab("respond");
      showRespondSubpanel("locked");
      return;
    }

    state.inviteCode = res.invite_code || payload.code || null;
    openFormForHousehold({
      editSession: false,
      openSignup: false,
      label: res.label,
      greeting: res.greeting,
      email: res.email || "",
      maxGuests: res.max_guests,
      guests: res.guests,
      language: res.language,
    });
  }

  async function tryRestoreEditSession() {
    try {
      const data = await apiJson("/api/v1/rsvp/me", { method: "GET" });
      if (!data || !data.household) return false;
      if (data.event) {
        if (state.capabilities) {
          state.capabilities.details_redacted = false;
          state.capabilities.rsvp_open = data.rsvp_open;
        }
        renderCapabilities();
        renderEvent(data.event);
      }
      const h = data.household;
      if (h.language && I18N[h.language]) {
        setLanguage(h.language);
      }
      openFormForHousehold({
        editSession: true,
        openSignup: false,
        label: h.label,
        greeting: h.greeting,
        email: h.email,
        language: h.language,
        maxGuests: h.max_guests,
        guests: h.guests,
        songRequest: h.song_request,
        message: h.message,
      });
      return true;
    } catch {
      return false;
    }
  }

  function extractTokenFromPath() {
    const match = window.location.pathname.match(/^\/i\/([^/?#]+)$/);
    if (!match) {
      return null;
    }
    let decoded = null;
    try {
      decoded = decodeURIComponent(match[1]);
    } catch {
      decoded = null;
    }
    if (decoded && window.history && typeof window.history.replaceState === "function") {
      window.history.replaceState(null, "", "/");
    }
    return decoded;
  }

  function bindEvents() {
    for (const btn of document.querySelectorAll(".lang-btn")) {
      btn.addEventListener("click", () => setLanguage(btn.dataset.lang));
    }

    $("theme-toggle").addEventListener("click", () => {
      const root = document.documentElement;
      const darkMedia = window.matchMedia("(prefers-color-scheme: dark)").matches;
      const current = root.dataset.theme || (darkMedia ? "dark" : "light");
      root.dataset.theme = current === "dark" ? "light" : "dark";
    });

    for (const tab of document.querySelectorAll(".desk-tab")) {
      tab.addEventListener("click", () => switchTab(tab.dataset.mode));
    }

    $("lookup-form").addEventListener("submit", async (e) => {
      e.preventDefault();
      const code = $("invite-code-input").value.trim();
      if (!code) {
        setFieldError("lookup-error", t("labelInviteCode"));
        return;
      }
      const btn = $("lookup-submit");
      btn.disabled = true;
      try {
        await lookupByCodeOrToken({ code });
      } catch (err) {
        setFieldError("lookup-error", err.message);
      } finally {
        btn.disabled = false;
      }
    });

    $("locked-try-another").addEventListener("click", () => {
      state.lockedInfo = null;
      state.inviteToken = null;
      showRespondSubpanel("lookup");
    });

    $("btn-change-invite").addEventListener("click", () => {
      state.inviteCode = null;
      state.inviteToken = null;
      showRespondSubpanel("lookup");
    });

    $("locked-send-otp").addEventListener("click", async () => {
      switchTab("edit");
      if (state.inviteToken) {
        try {
          await apiJson("/api/v1/otp/request", {
            method: "POST",
            body: JSON.stringify({
              invite_token: state.inviteToken,
              language: state.lang,
            }),
          });
          $("otp-request-status").textContent = t("otpSent");
          $("otp-request-status").hidden = false;
          $("otp-code-input").focus();
        } catch (err) {
          setFieldError("otp-request-error", err.message);
        }
      } else {
        $("otp-email-input").focus();
      }
    });

    $("add-guest-btn").addEventListener("click", () => {
      if (state.guests.length < state.maxGuests) {
        state.guests.push({
          id: null,
          name: "",
          status: "attending",
          dietary_tags: [],
          dietary_notes: "",
        });
        renderGuestRows();
      }
    });

    $("rsvp-form").addEventListener("submit", async (e) => {
      e.preventDefault();
      setFieldError("rsvp-error", "");
      const btn = $("rsvp-submit");
      btn.disabled = true;

      try {
        const guests = state.guests.map((g) => ({
          id: g.id || undefined,
          name: g.name.trim(),
          status: g.status,
          dietary_tags: g.status === "declined" ? [] : g.dietary_tags,
          dietary_notes: g.status === "declined" ? "" : g.dietary_notes.trim(),
        }));

        let receipt;
        if (state.editSession) {
          receipt = await apiJson("/api/v1/rsvp/me", {
            method: "PUT",
            body: JSON.stringify({
              language: $("rsvp-lang").value,
              guests,
              song_request: $("rsvp-song").value.trim(),
              message: $("rsvp-message").value.trim(),
            }),
          });
        } else {
          receipt = await apiJson("/api/v1/rsvp", {
            method: "POST",
            body: JSON.stringify({
              invite_code: state.inviteCode || undefined,
              invite_token: state.inviteToken || undefined,
              household_label: $("rsvp-household-label").value.trim() || undefined,
              email: $("rsvp-email").value.trim(),
              language: $("rsvp-lang").value,
              guests,
              song_request: $("rsvp-song").value.trim(),
              message: $("rsvp-message").value.trim(),
            }),
          });
        }

        renderReceipt(receipt);
      } catch (err) {
        setFieldError("rsvp-error", err.message);
      } finally {
        btn.disabled = Boolean(state.capabilities && !state.capabilities.rsvp_open);
      }
    });

    $("btn-sign-out").addEventListener("click", async () => {
      try {
        await apiJson("/api/v1/rsvp/logout", { method: "POST", body: "{}" });
      } catch {
        // Ignore network errors on logout and reset local view.
      }
      state.editSession = false;
      if (state.capabilities && !state.capabilities.require_invite_code) {
        openFormForHousehold({ openSignup: true, maxGuests: 6, guests: [] });
      } else {
        showRespondSubpanel("lookup");
      }
    });

    $("receipt-print").addEventListener("click", () => window.print());
    $("receipt-edit").addEventListener("click", () => switchTab("edit"));

    $("otp-request-form").addEventListener("submit", async (e) => {
      e.preventDefault();
      setFieldError("otp-request-error", "");
      $("otp-request-status").hidden = true;
      const email = $("otp-email-input").value.trim();
      if (!email && !state.inviteToken) {
        setFieldError("otp-request-error", t("labelEmail"));
        return;
      }
      const btn = $("otp-request-btn");
      btn.disabled = true;
      try {
        await apiJson("/api/v1/otp/request", {
          method: "POST",
          body: JSON.stringify({
            email: email || undefined,
            invite_token: email ? undefined : state.inviteToken || undefined,
            language: state.lang,
          }),
        });
        $("otp-request-status").textContent = t("otpSent");
        $("otp-request-status").hidden = false;
        $("otp-code-input").focus();
      } catch (err) {
        setFieldError("otp-request-error", err.message);
      } finally {
        btn.disabled = false;
      }
    });

    $("otp-verify-form").addEventListener("submit", async (e) => {
      e.preventDefault();
      setFieldError("otp-verify-error", "");
      const code = $("otp-code-input").value.replace(/\D/g, "");
      const email = $("otp-email-input").value.trim();
      const btn = $("otp-verify-btn");
      btn.disabled = true;
      try {
        const res = await apiJson("/api/v1/otp/verify", {
          method: "POST",
          body: JSON.stringify({
            email: email || undefined,
            invite_token: email ? undefined : state.inviteToken || undefined,
            code,
          }),
        });
        if (res.event) {
          if (state.capabilities) {
            state.capabilities.details_redacted = false;
            state.capabilities.rsvp_open = res.rsvp_open;
          }
          renderCapabilities();
          renderEvent(res.event);
        }
        const h = res.household;
        if (h.language && I18N[h.language]) {
          setLanguage(h.language);
        }
        openFormForHousehold({
          editSession: true,
          openSignup: false,
          label: h.label,
          greeting: h.greeting,
          email: h.email,
          language: h.language,
          maxGuests: h.max_guests,
          guests: h.guests,
          songRequest: h.song_request,
          message: h.message,
        });
      } catch (err) {
        setFieldError("otp-verify-error", err.message);
      } finally {
        btn.disabled = false;
      }
    });
  }

  async function init() {
    bindEvents();

    const browserLang = (navigator.language || "en").slice(0, 2).toLowerCase();
    if (I18N[browserLang]) {
      setLanguage(browserLang);
    } else {
      setLanguage("en");
    }

    try {
      const data = await apiJson("/api/v1/event", { method: "GET" });
      state.capabilities = data.capabilities;
      if (data.event && data.event.settings && I18N[data.event.settings.default_language]) {
        if (!I18N[browserLang]) {
          setLanguage(data.event.settings.default_language);
        }
      }
      renderCapabilities();
      renderEvent(data.event);
    } catch (err) {
      showGlobalError(err.message);
      return;
    }

    const restored = await tryRestoreEditSession();
    if (restored) {
      return;
    }

    state.inviteToken = extractTokenFromPath();
    if (state.inviteToken) {
      try {
        await lookupByCodeOrToken({ token: state.inviteToken });
        return;
      } catch (err) {
        setFieldError("lookup-error", err.message);
      }
    }

    if (state.capabilities && !state.capabilities.require_invite_code) {
      openFormForHousehold({ openSignup: true, maxGuests: 6, guests: [] });
    } else {
      showRespondSubpanel("lookup");
    }
  }

  let loadedVenueMapKey = "";
  let venueMapPinPct = null;

  function layoutVenueMap() {
    if (!venueMapPinPct) {
      return;
    }
    const grid = $("venue-map-grid");
    const viewport = grid ? grid.parentElement : null;
    const pin = viewport ? viewport.querySelector(".venue-map-pin") : null;
    if (!grid || !viewport || !pin) {
      return;
    }
    const gridW = 768;
    const gridH = 768;
    const vw = viewport.clientWidth;
    const vh = viewport.clientHeight;
    if (vw <= 0 || vh <= 0) {
      return;
    }
    const pinPxX = (venueMapPinPct.x / 100) * gridW;
    const pinPxY = (venueMapPinPct.y / 100) * gridH;
    const gridLeft = Math.min(0, Math.max(vw - gridW, vw / 2 - pinPxX));
    const gridTop = Math.min(0, Math.max(vh - gridH, vh / 2 - pinPxY));
    grid.style.left = `${gridLeft.toFixed(1)}px`;
    grid.style.top = `${gridTop.toFixed(1)}px`;
    pin.style.left = `${(gridLeft + pinPxX).toFixed(1)}px`;
    pin.style.top = `${(gridTop + pinPxY).toFixed(1)}px`;
  }

  window.addEventListener("resize", layoutVenueMap);

  function isAppleMobile() {
    return /iPad|iPhone|iPod/.test(navigator.userAgent) ||
      (navigator.platform === "MacIntel" && navigator.maxTouchPoints > 1);
  }

  function isMobilePlatform() {
    return isAppleMobile() || /Android|Mobile/i.test(navigator.userAgent);
  }

  function buildMapsHref(addrText) {
    const encoded = encodeURIComponent(addrText);
    if (isAppleMobile()) {
      return `https://maps.apple.com/?q=${encoded}`;
    }
    if (isMobilePlatform()) {
      return `geo:0,0?q=${encoded}`;
    }
    return `https://www.google.com/maps/search/?api=1&query=${encoded}`;
  }

  function applyMapLink(el, href, openInNewTab) {
    el.href = href;
    if (openInNewTab) {
      el.setAttribute("target", "_blank");
      el.setAttribute("rel", "noopener noreferrer");
    } else {
      el.removeAttribute("target");
      el.removeAttribute("rel");
    }
  }

  function formatCoords(lat, lon) {
    const ns = lat >= 0 ? "N" : "S";
    const ew = lon >= 0 ? "E" : "W";
    return `${Math.abs(lat).toFixed(4)}\u00b0 ${ns}, ${Math.abs(lon).toFixed(4)}\u00b0 ${ew}`;
  }

  function resetVenueMap() {
    loadedVenueMapKey = "";
    venueMapPinPct = null;
    const section = $("venue-map-section");
    if (section) {
      section.hidden = true;
    }
    const grid = $("venue-map-grid");
    if (grid) {
      grid.replaceChildren();
    }
  }

  async function loadVenueMap(venueName, addrText, mapsHref, osmSearchHref) {
    const key = `${venueName}|${addrText}`;
    if (loadedVenueMapKey === key) {
      return;
    }
    loadedVenueMapKey = key;

    let meta;
    try {
      const resp = await fetch("/api/v1/venue-map", {
        method: "GET",
        headers: { Accept: "application/json" },
      });
      if (!resp.ok) {
        resetVenueMap();
        loadedVenueMapKey = key;
        return;
      }
      meta = await resp.json();
    } catch (_err) {
      resetVenueMap();
      return;
    }

    if (loadedVenueMapKey !== key) {
      return;
    }

    const section = $("venue-map-section");
    const grid = $("venue-map-grid");
    const osmUrl = typeof meta.osm_url === "string" && meta.osm_url ? meta.osm_url : osmSearchHref;
    const attrUrl = typeof meta.attribution_url === "string" ? meta.attribution_url : osmUrl;
    const pinX = Number(meta.pin_x_pct);
    const pinY = Number(meta.pin_y_pct);
    if (!Number.isFinite(pinX) || !Number.isFinite(pinY)) {
      resetVenueMap();
      return;
    }

    venueMapPinPct = { x: pinX, y: pinY };
    grid.replaceChildren();

    const version = encodeURIComponent(String(meta.version || ""));
    let failed = false;
    for (let i = 0; i < 9; i += 1) {
      const img = document.createElement("img");
      img.width = 256;
      img.height = 256;
      img.alt = "";
      img.decoding = "async";
      img.src = `/api/v1/venue-map/tile/${i}?v=${version}`;
      img.addEventListener("error", () => {
        if (!failed) {
          failed = true;
          resetVenueMap();
          loadedVenueMapKey = key;
        }
      });
      grid.appendChild(img);
    }

    $("venue-map-title").textContent = venueName || addrText;
    $("venue-map-address").textContent = venueName ? addrText : "";
    $("venue-map-address").hidden = !venueName;
    const frameLink = $("venue-map-frame-link");
    const isMobile = isMobilePlatform();
    if (isMobile) {
      applyMapLink(frameLink, mapsHref, false);
      frameLink.setAttribute("aria-label", t("openInMaps"));
    } else {
      applyMapLink(frameLink, osmUrl, true);
      frameLink.setAttribute("aria-label", t("openStreetMap"));
    }
    applyMapLink($("venue-map-card-link"), mapsHref, !isMobile);
    $("venue-map-card-osm").href = osmUrl;
    $("venue-osm-link").href = osmUrl;
    $("venue-map-attr").href = attrUrl;

    const coordsEl = $("venue-map-coords");
    if (Number.isFinite(meta.lat) && Number.isFinite(meta.lon)) {
      coordsEl.textContent = formatCoords(meta.lat, meta.lon);
      coordsEl.hidden = false;
    } else {
      coordsEl.hidden = true;
    }

    section.hidden = false;
    layoutVenueMap();
  }

  document.addEventListener("DOMContentLoaded", init);
})();
