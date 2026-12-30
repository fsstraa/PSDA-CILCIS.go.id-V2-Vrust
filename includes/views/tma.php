    <!-- VIEW 2: DATA TMA, PCH, PDA REAL-TIME & GRAFIK + POPUP PETA WEBGIS      -->
    <!-- ======================================================================= -->
    <section id="view-tma" class="view-panel bg-slate-50">
      <div class="max-w-7xl mx-auto px-3 sm:px-6 lg:px-8 py-4 sm:py-6 space-y-5 sm:space-y-6">

        <!-- Header Ringkas + Tombol Pop Up Tampilkan Peta -->
        <div class="bg-white rounded-2xl border border-slate-200/90 px-4 sm:px-6 py-4 shadow-sm flex flex-col lg:flex-row lg:items-center justify-between gap-3.5">
          <div class="min-w-0">
            <h2 class="text-base sm:text-xl font-black text-jabar-navy leading-snug">Data TMA, PCH &amp; PDA WS Ciliwung-Cisadane</h2>
            <p class="text-[11px] sm:text-xs text-slate-500 mt-0.5">Pemantauan tinggi muka air (TMA), pos curah hujan (PCH), pos duga air (PDA), dan grafik historis real-time.</p>
          </div>
          <div class="flex flex-wrap items-center gap-2 sm:gap-2.5 shrink-0">
            <div class="bg-slate-50 px-2.5 py-1.5 rounded-xl border border-slate-200 text-[11px] flex items-center gap-1.5">
              <i class="ph-bold ph-clock-countdown text-amber-500 shrink-0"></i>
              <span id="tmaSyncTime" class="font-bold text-slate-800 tabular-nums">14:00:00 WIB</span>
            </div>
            <div class="bg-emerald-50 border border-emerald-200 text-emerald-700 px-2.5 py-1.5 rounded-xl text-[11px] font-bold flex items-center gap-1.5">
              <span class="w-2 h-2 rounded-full bg-emerald-500 animate-pulse shrink-0"></span>
              <span>Real-Time</span>
            </div>
            <button type="button" onclick="refreshTMADataManual()" class="px-3 py-1.5 sm:py-2 rounded-xl bg-white hover:bg-slate-50 text-jabar-navy border border-slate-200 text-xs font-bold shadow-sm flex items-center gap-1.5 transition-all" title="Muat Ulang Data Terkini">
              <i class="ph-bold ph-arrows-clockwise text-sm text-sky-600"></i>
              <span>Segarkan</span>
            </button>
            <button type="button" onclick="openWebgisMapModal()" class="px-3.5 sm:px-4 py-2 rounded-xl bg-jabar-navy hover:bg-jabar-blue text-white border border-jabar-gold/50 text-xs font-bold shadow-md flex items-center gap-1.5 transition-all">
              <i class="ph-bold ph-map-trifold text-sm text-jabar-gold"></i>
              <span>Tampilkan Peta</span>
            </button>
          </div>
        </div>

        <!-- Kartu TMA Real-Time (Katulampa, Empang, Depok, Kali Bekasi) -->
        <div id="tmaCardsGrid" class="grid grid-cols-1 md:grid-cols-2 gap-4 sm:gap-6"></div>

        <!-- Visualisasi Historis TMA Modern & Smooth (Chart.js) -->
        <div id="tmaGrafikSection" class="glass-panel rounded-2xl sm:rounded-3xl p-4 sm:p-6 lg:p-8 border border-slate-200/80 shadow-lg space-y-4 relative overflow-hidden">
          <div class="absolute top-0 left-0 right-0 h-1 bg-gradient-to-r from-sky-500 via-emerald-500 to-violet-500"></div>
          <div class="flex flex-col sm:flex-row sm:items-center justify-between gap-2 border-b border-slate-100 pb-3">
            <div>
              <h3 class="text-sm sm:text-base font-black text-jabar-navy">Grafik Tren Tinggi Muka Air (TMA)</h3>
              <p class="text-[11px] text-slate-500">Klik nama pos pada legenda untuk menampilkan atau menyembunyikan garis grafik.</p>
            </div>
            <div id="tmaChartLegend" class="flex flex-wrap items-center gap-2"></div>
          </div>

          <div class="h-60 sm:h-80 lg:h-96 w-full relative">
            <canvas id="tmaChartCanvas"></canvas>
          </div>
        </div>

        <!-- Data Pos Curah Hujan (PCH) & Pos Duga Air (PDA) WS Ciliwung-Cisadane -->
        <div id="pchPdaSection" class="bg-white rounded-2xl sm:rounded-3xl p-4 sm:p-6 border border-slate-200/80 shadow-sm space-y-4">
          <div class="flex flex-col sm:flex-row sm:items-center justify-between gap-3 border-b border-slate-100 pb-3">
            <div>
              <h3 class="text-sm sm:text-base font-black text-jabar-navy">Jaringan Pos Curah Hujan (PCH) &amp; Pos Duga Air (PDA)</h3>
              <p class="text-[11px] text-slate-500">Sebaran stasiun hidrologi aktif di Wilayah Sungai Ciliwung-Cisadane (BBWS &amp; UPTD PSDA).</p>
            </div>
            <div class="flex items-center gap-1.5 bg-slate-100 p-1 rounded-xl self-start sm:self-auto">
              <button type="button" onclick="filterPchPdaTab('semua')" data-pchpda-tab="semua" class="px-3 py-1 rounded-lg text-xs font-bold bg-jabar-navy text-white transition-all">Semua</button>
              <button type="button" onclick="filterPchPdaTab('pch')" data-pchpda-tab="pch" class="px-3 py-1 rounded-lg text-xs font-bold text-slate-600 hover:text-jabar-navy transition-all">PCH</button>
              <button type="button" onclick="filterPchPdaTab('pda')" data-pchpda-tab="pda" class="px-3 py-1 rounded-lg text-xs font-bold text-slate-600 hover:text-jabar-navy transition-all">PDA</button>
            </div>
          </div>

          <div id="pchPdaCardsGrid" class="grid grid-cols-1 sm:grid-cols-2 lg:grid-cols-3 gap-3 sm:gap-4"></div>
        </div>

        <!-- Legend Ambang Batas Siaga Banjir -->
        <div id="tmaSiagaSection" class="bg-white rounded-2xl sm:rounded-3xl p-4 sm:p-6 border border-slate-200/80 shadow-sm space-y-3">
          <h4 class="text-[11px] sm:text-xs font-bold text-slate-700 uppercase tracking-wider">Kriteria Status Siaga Banjir Bendung Katulampa (Batas Elevasi):</h4>
          <div class="grid grid-cols-2 lg:grid-cols-4 gap-2.5 sm:gap-3 text-xs">
            <div class="p-3 rounded-xl sm:rounded-2xl bg-emerald-50 border border-emerald-200 text-emerald-800">
              <span class="font-black text-sm block">Normal</span>
              <span class="text-[11px] text-emerald-600">&le; 50 cm (Aman)</span>
            </div>
            <div class="p-3 rounded-xl sm:rounded-2xl bg-sky-50 border border-sky-200 text-sky-800">
              <span class="font-black text-sm block">Siaga 4</span>
              <span class="text-[11px] text-sky-600">51 - 80 cm</span>
            </div>
            <div class="p-3 rounded-xl sm:rounded-2xl bg-amber-50 border border-amber-200 text-amber-800">
              <span class="font-black text-sm block">Siaga 3</span>
              <span class="text-[11px] text-amber-600">81 - 150 cm</span>
            </div>
            <div class="p-3 rounded-xl sm:rounded-2xl bg-rose-50 border border-rose-200 text-rose-800">
              <span class="font-black text-sm block">Siaga 2 / 1</span>
              <span class="text-[11px] text-rose-600">&gt; 150 cm (Bahaya)</span>
            </div>
          </div>
        </div>
      </div>

      <!-- Popup Modal Peta WebGIS Interaktif -->
      <div id="webgisMapModal" class="fixed inset-0 z-50 hidden bg-slate-900/75 p-3 sm:p-5 flex items-center justify-center" role="dialog" aria-modal="true" aria-labelledby="webgisMapModalTitle">
        <div class="w-full h-full max-w-[1440px] mx-auto bg-white rounded-2xl overflow-hidden shadow-2xl border border-slate-200 flex flex-col">
          <div class="bg-white border-b border-slate-200 px-4 sm:px-6 py-3 grid grid-cols-1 md:grid-cols-3 items-center gap-3 shrink-0">
            <div class="min-w-0 text-center md:text-left">
              <h3 id="webgisMapModalTitle" class="text-sm sm:text-base font-black text-jabar-navy truncate">Peta Interaktif WebGIS WS Ciliwung-Cisadane</h3>
              <p class="text-[11px] text-slate-500 truncate">Wilayah sungai, irigasi, situ, dan batas administrasi.</p>
            </div>
            <div class="w-full max-w-sm mx-auto">
              <div class="relative">
                <i class="ph-bold ph-magnifying-glass absolute left-3 top-1/2 -translate-y-1/2 text-slate-400 text-sm pointer-events-none"></i>
                <input id="webgisModalSearchInput" type="search" placeholder="Ketik Kab/Kota, Kecamatan, Desa..." class="w-full pl-9 pr-3 py-1.5 rounded-xl border border-slate-200 bg-slate-50 focus:bg-white focus:border-sky-500 focus:outline-none text-xs font-semibold text-jabar-navy" autocomplete="off">
              </div>
            </div>
            <div class="flex items-center justify-center md:justify-end gap-2 shrink-0">
              <a href="webgis/peta-3d.html" target="_blank" rel="noopener" class="px-3 py-1.5 rounded-xl bg-slate-100 hover:bg-slate-200 text-jabar-navy text-xs font-bold flex items-center gap-1.5 transition-colors">
                <i class="ph-bold ph-cube text-sm"></i>
                <span>Peta 3D</span>
              </a>
              <button type="button" onclick="closeWebgisMapModal()" class="px-3.5 py-1.5 rounded-xl bg-jabar-navy hover:bg-jabar-blue text-white text-xs font-bold flex items-center gap-1.5 transition-colors shadow-sm" aria-label="Tutup Peta">
                <i class="ph-bold ph-x text-sm"></i>
                <span>Tutup Peta</span>
              </button>
            </div>
          </div>
          <div class="flex-1 bg-slate-100 relative">
            <iframe
              id="webgisTmaFrame"
              data-src="webgis/index.html?embed=1&v=20261230-wilayah2"
              class="w-full h-full border-0 block"
              title="WebGIS Sumber Daya Air UPTD PSDA WS Ciliwung-Cisadane"
              allowfullscreen>
            </iframe>
          </div>
        </div>
      </div>

      <script src="webgis/data/pos-hidrologi.js?v=20261229-batas-big-14"></script>
    </section>

    <!-- ======================================================================= -->
