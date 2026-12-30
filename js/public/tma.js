/**
 * ------------------------------------------------------------------------------
 * 4. RENDER REAL-TIME MONITORING TINGGI MUKA AIR (TMA)
 * ------------------------------------------------------------------------------
 */
function renderTMACards() {
  const container = document.getElementById('tmaCardsGrid');
  if (!container || !currentPSDAData.monitoringTMA) return;

  container.innerHTML = '';

  currentPSDAData.monitoringTMA.forEach((pos) => {
    const statusMeta = hitungStatusTMA(pos.tinggi, pos.ambang);

    // Persentase indikator gauge
    const ambang = pos.ambang || {};
    const maxGauge = ambang.siaga1 ? ambang.siaga1 + 50 : 250;
    const persentase = Math.min(100, Math.round((pos.tinggi / maxGauge) * 100));

    const kodeStasiun = pos.kodeStasiun || `AWLR-${(pos.id || 'POS').toUpperCase()}`;
    const debitAir = typeof pos.debit !== 'undefined' ? `${pos.debit} m³/dtk` : '-';

    const card = document.createElement('div');
    card.className = `glass-panel rounded-2xl sm:rounded-3xl p-4 sm:p-6 border ${statusMeta.border} shadow-md sm:shadow-lg transition-all hover:shadow-xl relative overflow-hidden flex flex-col justify-between h-full`;

    card.innerHTML = `
      <div>
        <!-- Status Badge Top -->
        <div class="flex items-start justify-between gap-2 pb-3.5 border-b border-slate-100">
          <div class="min-w-0">
            <div class="flex flex-wrap items-center gap-1.5">
              <span class="text-[10px] font-bold text-slate-400 uppercase tracking-widest">${escapeHtml(pos.sungai)}</span>
              <span class="text-[9px] font-mono font-bold bg-slate-100 text-slate-600 px-2 py-0.5 rounded-md border border-slate-200">${escapeHtml(kodeStasiun)}</span>
            </div>
            <h3 class="text-lg sm:text-xl font-black text-jabar-navy mt-1 leading-snug">${escapeHtml(pos.namaPos)}</h3>
          </div>
          <div class="flex items-center gap-1.5 px-2.5 sm:px-3 py-1 sm:py-1.5 rounded-full ${statusMeta.bg} ${statusMeta.badgeColor} text-[11px] sm:text-xs font-black uppercase tracking-wider flex-shrink-0">
            <span class="w-2 h-2 rounded-full ${statusMeta.indicator}"></span>
            <span>${escapeHtml(pos.status)}</span>
          </div>
        </div>

        <!-- Main Elevation Gauge Display -->
        <div class="py-4 sm:py-5 flex flex-col sm:flex-row sm:items-center justify-between gap-3 sm:gap-4">
          <div>
            <p class="text-[11px] font-bold text-slate-400 uppercase tracking-wide">Tinggi Muka Air (TMA)</p>
            <div class="flex items-baseline gap-1.5 mt-0.5">
              <span class="text-4xl sm:text-5xl font-black ${statusMeta.textColor} tracking-tight tabular-nums">${escapeHtml(pos.tinggi)}</span>
              <span class="text-base sm:text-lg font-bold text-slate-500">cm</span>
            </div>
            <p class="text-[11px] font-semibold text-slate-500 mt-1">
              Estimasi Debit: <span class="font-bold text-jabar-navy tabular-nums">${escapeHtml(debitAir)}</span>
            </p>
          </div>

          <!-- Mini Weather & Telemetry Info -->
          <div class="bg-slate-50/90 border border-slate-200/70 rounded-xl px-3 py-2.5 text-xs space-y-1 sm:text-right sm:min-w-[175px]">
            <p class="font-bold text-slate-700 flex items-center sm:justify-end gap-1.5">
              <i class="ph-bold ph-cloud-sun text-sky-500 shrink-0"></i>
              <span>${escapeHtml(pos.kondisiCuaca || 'Berawan')}</span>
            </p>
            <p class="text-[11px] text-slate-500">Unit: <span class="font-semibold text-slate-800">${escapeHtml(pos.petugasPiket || 'Telemetri AWLR')}</span></p>
            ${pos.koordinatPos ? `<p class="text-[10px] font-mono text-slate-400 truncate"><i class="ph-fill ph-map-pin text-rose-500"></i> ${escapeHtml(pos.koordinatPos)}</p>` : ''}
          </div>
        </div>
      </div>

      <div>
        <!-- Progress Meter Bar -->
        <div class="space-y-1.5">
          <div class="flex flex-col sm:flex-row sm:items-center sm:justify-between gap-0.5 text-[11px] font-semibold text-slate-500">
            <span>Level Tampungan: <strong class="text-slate-700 tabular-nums">${persentase}%</strong></span>
            <span class="text-[10px] sm:text-[11px] text-slate-400 tabular-nums">Siaga 4: ${ambang.siaga4 ?? '-'} cm &bull; Siaga 1: ${ambang.siaga1 ?? '-'} cm</span>
          </div>
          <div class="w-full h-2.5 sm:h-3 rounded-full bg-slate-100 overflow-hidden p-0.5 border border-slate-200">
            <div class="h-full rounded-full transition-all duration-700 ${statusMeta.barColor}" style="width: ${persentase}%"></div>
          </div>
        </div>

        <!-- Card Footer: Last Update -->
        <div class="mt-4 sm:mt-5 pt-3.5 border-t border-slate-100 flex flex-wrap items-center justify-between gap-2 text-[11px] text-slate-400">
          <span class="flex items-center gap-1.5 text-sky-600 font-bold">
            <i class="ph-bold ph-broadcast text-sky-500"></i>
            <span>Pos Telemetri AWLR</span>
          </span>
          <span>Update: <strong class="text-slate-600">${formatTanggalIndo(pos.lastUpdate)}</strong></span>
        </div>
      </div>
    `;

    container.appendChild(card);
  });

  renderBerandaTMAMini();
}


async function refreshTMADataManual() {
  showToast('Menghubungi server telemetri resmi BBWS Ciliwung Cisadane & DSDA...', 'info');
  const syncRes = await syncOfficialTMAApi(true);
  if (syncRes.ok && syncRes.data && syncRes.data.monitoringTMA) {
    currentPSDAData = syncRes.data;
    renderTMACards();
    updateTMAChart();
    try {
      const frame = document.getElementById('webgisTmaFrame');
      if (frame && frame.contentWindow) frame.contentWindow.postMessage('refresh-webgis-tma', '*');
    } catch (_) {}
    showToast(syncRes.message || 'Data TMA resmi berhasil disinkronkan!', 'success');
    return;
  }

  const freshData = await fetchPSDAData();
  if (freshData && freshData.monitoringTMA && freshData.monitoringTMA.length) {
    currentPSDAData = freshData;
    renderTMACards();
    updateTMAChart();
    try {
      const frame = document.getElementById('webgisTmaFrame');
      if (frame && frame.contentWindow) frame.contentWindow.postMessage('refresh-webgis-tma', '*');
    } catch (_) {}
    showToast('Data TMA berhasil disegarkan dari server!', 'info');
  }
}

/**
 * ------------------------------------------------------------------------------
 * 5. CHART.JS VISUALISASI HISTORIS TMA MODERN & SMOOTH (4 POS, GRADIENT, CROSSHAIR)
 * ------------------------------------------------------------------------------
 */
const TMA_CHART_PALETTE = [
  { border: '#0ea5e9', top: 'rgba(14, 165, 233, 0.32)', bottom: 'rgba(14, 165, 233, 0.0)' },
  { border: '#10b981', top: 'rgba(16, 185, 129, 0.28)', bottom: 'rgba(16, 185, 129, 0.0)' },
  { border: '#f59e0b', top: 'rgba(245, 158, 11, 0.28)', bottom: 'rgba(245, 158, 11, 0.0)' },
  { border: '#8b5cf6', top: 'rgba(139, 92, 246, 0.28)', bottom: 'rgba(139, 92, 246, 0.0)' }
];

// Plugin kustom Chart.js: Garis Crosshair Vertikal + Garis Batas Ambang Siaga 4
const tmaModernOverlayPlugin = {
  id: 'tmaModernOverlay',
  afterDraw(chart) {
    const { ctx, chartArea, scales } = chart;
    if (!chartArea || !scales.y) return;

    // 1. Garis putus-putus Ambang Siaga 4 untuk pos pertama yang sedang aktif/terlihat
    const posList = (currentPSDAData && currentPSDAData.monitoringTMA) || [];
    let activePos = null;
    for (let i = 0; i < posList.length; i++) {
      if (chart.isDatasetVisible(i)) {
        activePos = posList[i];
        break;
      }
    }

    if (activePos && activePos.ambang && activePos.ambang.siaga4) {
      const siaga4Val = activePos.ambang.siaga4;
      const yPos = scales.y.getPixelForValue(siaga4Val);
      if (yPos >= chartArea.top && yPos <= chartArea.bottom) {
        ctx.save();
        ctx.beginPath();
        ctx.setLineDash([6, 4]);
        ctx.lineWidth = 1.5;
        ctx.strokeStyle = 'rgba(239, 68, 68, 0.65)';
        ctx.moveTo(chartArea.left, yPos);
        ctx.lineTo(chartArea.right, yPos);
        ctx.stroke();

        // Label Ambang Siaga 4 (terjepit aman di dalam area grafik agar tidak terpotong di HP)
        const labelText = `Batas Siaga 4 (${activePos.namaPos}): ${siaga4Val} cm`;
        ctx.font = '700 10px "Plus Jakarta Sans", sans-serif';
        const textWidth = ctx.measureText(labelText).width;
        const boxWidth = Math.min(textWidth + 12, Math.max(80, chartArea.right - chartArea.left - 8));
        const boxX = Math.max(chartArea.left + 4, chartArea.right - boxWidth - 4);
        const boxY = Math.max(chartArea.top + 4, yPos - 20);

        ctx.fillStyle = 'rgba(254, 242, 242, 0.92)';
        ctx.strokeStyle = 'rgba(252, 165, 165, 0.9)';
        ctx.setLineDash([]);
        ctx.lineWidth = 1;
        ctx.beginPath();
        ctx.roundRect(boxX, boxY, boxWidth, 17, 6);
        ctx.fill();
        ctx.stroke();

        ctx.fillStyle = '#dc2626';
        ctx.fillText(labelText, boxX + 6, boxY + 12, boxWidth - 12);
        ctx.restore();
      }
    }

    // 2. Garis Crosshair Vertikal saat kursor diarahkan (hover)
    const activeElements = chart.tooltip && chart.tooltip.getActiveElements ? chart.tooltip.getActiveElements() : [];
    if (activeElements.length > 0) {
      const x = activeElements[0].element.x;
      ctx.save();
      ctx.beginPath();
      ctx.setLineDash([4, 4]);
      ctx.lineWidth = 1.5;
      ctx.strokeStyle = 'rgba(15, 43, 92, 0.35)';
      ctx.moveTo(x, chartArea.top);
      ctx.lineTo(x, chartArea.bottom);
      ctx.stroke();
      ctx.restore();
    }
  }
};

function buildTMADatasets(ctx) {
  const posList = (currentPSDAData && currentPSDAData.monitoringTMA) || [];
  return posList.map((pos, idx) => {
    const pal = TMA_CHART_PALETTE[idx % TMA_CHART_PALETTE.length];
    const grad = ctx.createLinearGradient(0, 0, 0, 340);
    grad.addColorStop(0, pal.top);
    grad.addColorStop(1, pal.bottom);

    return {
      label: pos.namaPos,
      data: pos.histori || [],
      borderColor: pal.border,
      backgroundColor: grad,
      fill: true,
      cubicInterpolationMode: 'monotone',
      tension: 0.42,
      borderWidth: 3,
      pointRadius: 0,
      pointHoverRadius: 7,
      pointHoverBackgroundColor: pal.border,
      pointHoverBorderColor: '#ffffff',
      pointHoverBorderWidth: 3,
      pointHitRadius: 20
    };
  });
}

function initTMAChart() {
  const canvas = document.getElementById('tmaChartCanvas');
  if (!canvas || !currentPSDAData.monitoringTMA || !currentPSDAData.monitoringTMA.length) return;

  const firstPos = currentPSDAData.monitoringTMA[0];
  const labels = (firstPos && firstPos.historiWaktu) || ['12:00', '13:00', '14:00', '15:00', '16:00', 'Sekarang'];
  const ctx = canvas.getContext('2d');

  if (tmaChartInstance) {
    tmaChartInstance.destroy();
  }

  tmaChartInstance = new Chart(ctx, {
    type: 'line',
    data: {
      labels: labels,
      datasets: buildTMADatasets(ctx)
    },
    plugins: [tmaModernOverlayPlugin],
    options: {
      responsive: true,
      maintainAspectRatio: false,
      interaction: {
        mode: 'index',
        intersect: false
      },
      animation: {
        duration: 1100,
        easing: 'easeOutQuart'
      },
      transitions: {
        active: {
          animation: { duration: 250 }
        }
      },
      plugins: {
        legend: { display: false },
        tooltip: {
          backgroundColor: 'rgba(7, 25, 56, 0.94)',
          titleColor: '#f8fafc',
          bodyColor: '#e2e8f0',
          borderColor: 'rgba(212, 175, 55, 0.45)',
          borderWidth: 1,
          titleFont: { family: 'Plus Jakarta Sans', size: 12, weight: '800' },
          bodyFont: { family: 'Plus Jakarta Sans', size: 11, weight: '600' },
          padding: 12,
          cornerRadius: 14,
          boxPadding: 6,
          usePointStyle: true,
          callbacks: {
            title: function (items) {
              return items.length ? `Jam Pantauan: ${items[0].label} WIB` : '';
            },
            label: function (ctxItem) {
              const pos = currentPSDAData.monitoringTMA[ctxItem.datasetIndex];
              const val = ctxItem.raw;
              const st = pos ? hitungStatusTMA(val, pos.ambang).text : 'Normal';
              return ` ${ctxItem.dataset.label}: ${val} cm (${st})`;
            }
          }
        }
      },
      scales: {
        y: {
          beginAtZero: true,
          suggestedMax: 350,
          border: { display: false },
          grid: {
            color: 'rgba(226, 232, 240, 0.75)',
            drawTicks: false
          },
          ticks: {
            padding: 10,
            color: '#64748b',
            font: { family: 'Plus Jakarta Sans', size: 11, weight: '600' },
            callback: (v) => v + ' cm'
          }
        },
        x: {
          border: { display: false },
          grid: { display: false },
          ticks: {
            padding: 8,
            color: '#64748b',
            font: { family: 'Plus Jakarta Sans', size: 11, weight: '700' }
          }
        }
      }
    }
  });

  renderTMAChartLegend();
}

function renderTMAChartLegend() {
  const legendContainer = document.getElementById('tmaChartLegend');
  if (!legendContainer || !currentPSDAData.monitoringTMA) return;

  legendContainer.innerHTML = '';

  currentPSDAData.monitoringTMA.forEach((pos, idx) => {
    const pal = TMA_CHART_PALETTE[idx % TMA_CHART_PALETTE.length];
    const isVisible = tmaChartInstance ? tmaChartInstance.isDatasetVisible(idx) : true;

    const btn = document.createElement('button');
    btn.type = 'button';
    btn.className = `chart-chip ${isVisible ? '' : 'inactive'}`;
    btn.innerHTML = `
      <span class="w-2.5 h-2.5 rounded-full flex-shrink-0" style="background-color: ${pal.border}"></span>
      <span>${escapeHtml(pos.namaPos)}</span>
      <span class="font-mono text-[10px] text-slate-400">(${pos.tinggi} cm)</span>
    `;
    btn.onclick = () => toggleTMADataset(idx);
    legendContainer.appendChild(btn);
  });
}

function toggleTMADataset(idx) {
  if (!tmaChartInstance) return;
  const isVisible = tmaChartInstance.isDatasetVisible(idx);
  tmaChartInstance.setDatasetVisibility(idx, !isVisible);
  tmaChartInstance.update();
  renderTMAChartLegend();
}

function updateTMAChart() {
  const canvas = document.getElementById('tmaChartCanvas');
  if (!tmaChartInstance || !canvas) {
    initTMAChart();
    return;
  }

  const posList = currentPSDAData.monitoringTMA || [];
  if (posList.length !== tmaChartInstance.data.datasets.length) {
    initTMAChart();
    return;
  }

  if (posList[0] && posList[0].historiWaktu) {
    tmaChartInstance.data.labels = posList[0].historiWaktu;
  }

  posList.forEach((pos, idx) => {
    if (tmaChartInstance.data.datasets[idx]) {
      tmaChartInstance.data.datasets[idx].data = pos.histori || [];
      tmaChartInstance.data.datasets[idx].label = pos.namaPos;
    }
  });

  tmaChartInstance.update();
  renderTMAChartLegend();
}

let activePchPdaTab = 'semua';

function filterPchPdaTab(tab) {
  activePchPdaTab = tab || 'semua';
  document.querySelectorAll('[data-pchpda-tab]').forEach((btn) => {
    const aktif = btn.getAttribute('data-pchpda-tab') === activePchPdaTab;
    btn.className = aktif
      ? 'px-3 py-1 rounded-lg text-xs font-bold bg-jabar-navy text-white transition-all'
      : 'px-3 py-1 rounded-lg text-xs font-bold text-slate-600 hover:text-jabar-navy transition-all';
  });
  renderPCHPDAStats();
}

function renderPCHPDAStats() {
  const grid = document.getElementById('pchPdaCardsGrid');
  if (!grid) return;

  const data = window.DATA || {};
  const pchList = ((data.posPCH && data.posPCH.features) || []).map((f) => ({ jenis: 'PCH', props: f.properties || {}, coords: f.geometry && f.geometry.coordinates }));
  const pdaList = ((data.posPDA && data.posPDA.features) || []).map((f) => ({ jenis: 'PDA', props: f.properties || {}, coords: f.geometry && f.geometry.coordinates }));

  let items = [];
  if (activePchPdaTab === 'pch') items = pchList;
  else if (activePchPdaTab === 'pda') items = pdaList;
  else items = [...pchList, ...pdaList];

  if (!items.length) {
    grid.innerHTML = '<p class="text-xs text-slate-500 col-span-full py-4 text-center">Data jaringan pos PCH &amp; PDA belum tersedia.</p>';
    return;
  }

  grid.innerHTML = items.map(({ jenis, props, coords }) => {
    const isPch = jenis === 'PCH';
    const badgeCls = isPch ? 'bg-sky-50 text-sky-700 border-sky-200' : 'bg-teal-50 text-teal-700 border-teal-200';
    const statusAlat = String(props.Status_Alat || props.Status || 'aktif').toLowerCase();
    const isOnline = statusAlat === 'online' || statusAlat === 'normal' || statusAlat === 'aktif';
    const statusDot = isOnline ? 'bg-emerald-500' : 'bg-slate-400';

    const nilaiUtama = isPch
      ? `${escapeHtml(props.Curah_Hujan_mm ?? '0')} mm`
      : (props.TMA_cm ? `${escapeHtml(props.TMA_cm)} cm` : (props.TMA_m ? `${escapeHtml(props.TMA_m)} m` : '-'));
    const labelNilai = isPch ? 'Curah Hujan' : 'Elevasi TMA';
    const koorText = Array.isArray(coords) ? `${coords[1].toFixed(4)}, ${coords[0].toFixed(4)}` : '';

    return `
      <div class="rounded-2xl border border-slate-200/90 bg-slate-50/60 p-3.5 sm:p-4 flex flex-col justify-between gap-2.5 hover:bg-white hover:shadow-sm transition-all">
        <div class="flex items-start justify-between gap-2">
          <div class="min-w-0">
            <div class="flex items-center gap-1.5 mb-1">
              <span class="text-[10px] font-black px-2 py-0.5 rounded-md border ${badgeCls}">${jenis}</span>
              ${props.Kode_Alat && props.Kode_Alat !== '-' ? `<span class="text-[10px] font-mono text-slate-500">${escapeHtml(props.Kode_Alat)}</span>` : ''}
            </div>
            <h4 class="text-xs sm:text-sm font-bold text-jabar-navy leading-snug line-clamp-2">${escapeHtml(props.NAMOBJ || 'Pos Hidrologi')}</h4>
          </div>
          <span class="inline-flex items-center gap-1 text-[10px] font-bold text-slate-600 bg-white px-2 py-0.5 rounded-full border border-slate-200 shrink-0">
            <span class="w-1.5 h-1.5 rounded-full ${statusDot}"></span>
            <span>${escapeHtml(props.Status_Alat || props.Status || 'Aktif')}</span>
          </span>
        </div>
        <div class="flex items-end justify-between gap-2 pt-2 border-t border-slate-200/70">
          <div>
            <span class="text-[10px] text-slate-400 uppercase font-semibold block">${labelNilai}</span>
            <span class="text-base sm:text-lg font-black text-jabar-navy tabular-nums">${nilaiUtama}</span>
          </div>
          <div class="text-right text-[10px] text-slate-500 min-w-0">
            <span class="block truncate max-w-[140px]">${escapeHtml(props.Sumber || 'BBWS / UPTD')}</span>
            ${koorText ? `<span class="font-mono text-slate-400">${koorText}</span>` : ''}
          </div>
        </div>
      </div>
    `;
  }).join('');
}

function ensureWebGISTMAReady() {
  renderTMACards();
  renderPCHPDAStats();
  requestAnimationFrame(() => {
    if (!tmaChartInstance) initTMAChart();
    else updateTMAChart();
  });
}

function openWebgisMapModal() {
  const modal = document.getElementById('webgisMapModal');
  if (!modal) return;
  modal.classList.remove('hidden');
  document.body.style.overflow = 'hidden';
  const frame = document.getElementById('webgisTmaFrame');
  if (frame && !frame.getAttribute('src')) {
    frame.setAttribute('src', frame.getAttribute('data-src') || 'webgis/index.html?embed=1&v=20261230-wilayah2');
  } else if (frame && frame.contentWindow) {
    try { frame.contentWindow.postMessage({ type: 'reset-view' }, '*'); } catch (_) {}
  }
  const searchInput = document.getElementById('webgisModalSearchInput');
  if (searchInput && !searchInput.dataset.bound) {
    searchInput.dataset.bound = '1';
    let timer = 0;
    const kirimCari = () => {
      const q = searchInput.value.trim();
      if (!q || !frame || !frame.contentWindow) return;
      frame.contentWindow.postMessage({ type: 'cari-wilayah', query: q }, '*');
    };
    searchInput.addEventListener('input', () => {
      clearTimeout(timer);
      timer = setTimeout(kirimCari, 350);
    });
    searchInput.addEventListener('keydown', (e) => {
      if (e.key === 'Enter') {
        e.preventDefault();
        clearTimeout(timer);
        kirimCari();
      }
    });
  }
}

function closeWebgisMapModal() {
  const modal = document.getElementById('webgisMapModal');
  if (!modal) return;
  modal.classList.add('hidden');
  document.body.style.overflow = '';
}

function openStatusTmaModal() {
  closeWebgisMapModal();
  ensureWebGISTMAReady();
}

function closeStatusTmaModal() {
  closeWebgisMapModal();
}

document.addEventListener('keydown', (e) => {
  if (e.key === 'Escape') {
    const modal = document.getElementById('webgisMapModal');
    if (modal && !modal.classList.contains('hidden')) {
      closeWebgisMapModal();
    }
  }
});

