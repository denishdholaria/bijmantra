import { useMemo, useState } from 'react';
import {
  Activity,
  ArrowDownRight,
  ArrowUpRight,
  CalendarDays,
  CheckCircle2,
  CircleHelp,
  Clock3,
  Expand,
  Play,
  RotateCcw,
  Sprout,
  Sun,
  Waves,
  Wind,
  X,
} from 'lucide-react';
import {
  illustrativeLinks,
  illustrativeNodes,
  illustrativeSnapshots,
  type EvidenceStatus,
  type MechanismNode,
} from '../domain/model';
import './living-orrery.css';

type ViewMode = 'cycles' | 'connections' | 'time';

const cx = 300;
const cy = 300;

function pointAt(angle: number, radius: number) {
  const radians = (angle * Math.PI) / 180;
  return {
    x: cx + Math.cos(radians) * radius,
    y: cy + Math.sin(radians) * radius,
  };
}

function statusLabel(status: EvidenceStatus) {
  return {
    observed: 'Observed',
    derived: 'Derived',
    modelled: 'Modelled',
    illustrative: 'Illustrative',
    unavailable: 'Not connected',
  }[status];
}

function kindIcon(kind: MechanismNode['kind']) {
  switch (kind) {
    case 'celestial':
      return <Sun size={16} strokeWidth={1.6} />;
    case 'seasonal':
      return <Waves size={16} strokeWidth={1.6} />;
    case 'phenology':
      return <Sprout size={16} strokeWidth={1.6} />;
    case 'environment':
    case 'abiotic-pressure':
      return <Wind size={16} strokeWidth={1.6} />;
    case 'biotic-pressure':
      return <Activity size={16} strokeWidth={1.6} />;
    case 'management':
      return <CalendarDays size={16} strokeWidth={1.6} />;
    case 'outcome':
      return <ArrowUpRight size={16} strokeWidth={1.6} />;
  }
}

export default function LivingOrrery() {
  const [selectedNodeId, setSelectedNodeId] = useState<string>('sowing');
  const [selectedSnapshot, setSelectedSnapshot] = useState(1);
  const [mode, setMode] = useState<ViewMode>('cycles');
  const [playing, setPlaying] = useState(false);
  const [showExploded, setShowExploded] = useState(false);

  const selectedNode = illustrativeNodes.find((node) => node.id === selectedNodeId)!;
  const snapshot = illustrativeSnapshots[selectedSnapshot];

  const relatedLinks = useMemo(
    () =>
      illustrativeLinks.filter(
        (link) => link.from === selectedNodeId || link.to === selectedNodeId,
      ),
    [selectedNodeId],
  );
  const relatedIds = new Set([
    selectedNodeId,
    ...relatedLinks.map((link) => (link.from === selectedNodeId ? link.to : link.from)),
  ]);

  const openConnectionMode = () => {
    setMode('connections');
    setShowExploded(true);
  };

  return (
    <main className="living-orrery-page">
      <header className="lo-topbar">
        <div className="lo-brand">
          <div className="lo-brand-mark" aria-hidden="true">
            <Sun size={19} strokeWidth={1.4} />
          </div>
          <div>
            <div className="lo-brand-title">BIJMANTRA <span>／</span> FIELD NOTES</div>
            <div className="lo-brand-subtitle">A living instrument for agricultural time</div>
          </div>
        </div>
        <div className="lo-topbar-right">
          <span className="lo-prototype-tag"><span /> CONCEPT STUDY 01</span>
          <span className="lo-topbar-divider" />
          <span className="lo-date-mark"><Clock3 size={14} /> TIME IS THE HIDDEN VARIABLE</span>
        </div>
      </header>

      <section className="lo-intro">
        <div className="lo-eyebrow"><span className="lo-eyebrow-line" /> THE LIVING ORRERY <span className="lo-eyebrow-line" /></div>
        <h1>Everything happens <em>in time.</em></h1>
        <p>
          The Sun sets the rhythm. Seasons shape the opportunity. Sowing places a crop on a trajectory.
          Biology and environment meet — and the harvest carries the history of their encounter.
        </p>
        <div className="lo-intro-foot">
          <span><span className="lo-green-dot" /> TIME · BIOLOGY · ENVIRONMENT · CONSEQUENCE</span>
          <span>AN EXPLORATORY SCIENTIFIC INTERFACE</span>
        </div>
      </section>

      <section className="lo-stage-layout" aria-label="Interactive agricultural time mechanism">
        <div className="lo-instrument-shell">
          <div className="lo-instrument-heading">
            <div>
              <span className="lo-section-kicker">MECHANISM / 001</span>
              <h2>The seasonal engine</h2>
            </div>
            <div className="lo-mode-switch" role="group" aria-label="Instrument view">
              <button className={mode === 'cycles' ? 'active' : ''} onClick={() => { setMode('cycles'); setShowExploded(false); }}>Cycles</button>
              <button className={mode === 'connections' ? 'active' : ''} onClick={() => { setMode('connections'); setShowExploded(true); }}>Relations</button>
              <button className={mode === 'time' ? 'active' : ''} onClick={() => setMode('time')}>Time</button>
            </div>
          </div>

          <div className={`lo-orbit-stage ${playing ? 'is-playing' : ''} ${showExploded ? 'is-exploded' : ''}`}>
            <div className="lo-orbit-halo lo-halo-one" />
            <div className="lo-orbit-halo lo-halo-two" />
            <svg className="lo-orbit-svg" viewBox="0 0 600 600" role="img" aria-label="Concentric instrument showing illustrative relationships among celestial cycles, season, sowing, crop development, and environmental pressures">
              <defs>
                <radialGradient id="lo-core-light">
                  <stop offset="0%" stopColor="#B9CFAF" stopOpacity="0.22" />
                  <stop offset="100%" stopColor="#B9CFAF" stopOpacity="0" />
                </radialGradient>
                <linearGradient id="lo-ring-metal" x1="0%" y1="0%" x2="100%" y2="100%">
                  <stop offset="0%" stopColor="#E3D1A1" />
                  <stop offset="48%" stopColor="#8A754A" />
                  <stop offset="100%" stopColor="#D8C18C" />
                </linearGradient>
                <filter id="lo-soft-glow" x="-80%" y="-80%" width="260%" height="260%">
                  <feGaussianBlur stdDeviation="3" result="blur" />
                  <feMerge><feMergeNode in="blur" /><feMergeNode in="SourceGraphic" /></feMerge>
                </filter>
              </defs>

              <circle cx={cx} cy={cy} r="166" fill="url(#lo-core-light)" />
              {[242, 218, 194, 165, 139, 112, 85, 58].map((r, i) => (
                <circle
                  key={r}
                  cx={cx}
                  cy={cy}
                  r={r}
                  className={`lo-svg-ring lo-svg-ring-${i}`}
                  stroke={i === 0 ? 'url(#lo-ring-metal)' : i === 3 ? '#9EB39A' : '#6F8179'}
                  strokeDasharray={i === 1 ? '1 7' : i === 4 ? '3 5' : undefined}
                />
              ))}

              {Array.from({ length: 120 }, (_, i) => {
                const angle = i * 3;
                const major = i % 10 === 0;
                const medium = i % 5 === 0;
                const outer = pointAt(angle - 90, 242);
                const inner = pointAt(angle - 90, 242 - (major ? 14 : medium ? 8 : 4));
                return <line key={i} x1={outer.x} y1={outer.y} x2={inner.x} y2={inner.y} className={major ? 'lo-tick lo-tick-major' : 'lo-tick'} />;
              })}

              {[0, 30, 60, 90, 120, 150, 180, 210, 240, 270, 300, 330].map((angle) => {
                const p = pointAt(angle - 90, 184);
                return <circle key={angle} cx={p.x} cy={p.y} r="1.4" className="lo-calibration-dot" />;
              })}

              {illustrativeLinks.map((link, i) => {
                const from = illustrativeNodes.find((n) => n.id === link.from)!;
                const to = illustrativeNodes.find((n) => n.id === link.to)!;
                const p1 = pointAt(from.angle, from.radius - 5);
                const p2 = pointAt(to.angle, to.radius - 5);
                const active = relatedIds.has(link.from) && relatedIds.has(link.to);
                const control = pointAt((from.angle + to.angle) / 2, 52 + (i % 2) * 12);
                return (
                  <g key={link.id} className={`lo-link ${active ? 'is-related' : ''} ${mode === 'connections' ? 'lo-link-emphasis' : ''}`}>
                    <path d={`M ${p1.x} ${p1.y} Q ${control.x} ${control.y} ${p2.x} ${p2.y}`} />
                    <circle cx={(p1.x + p2.x) / 2} cy={(p1.y + p2.y) / 2} r="2.1" />
                  </g>
                );
              })}

              {illustrativeNodes.map((node, i) => {
                const p = pointAt(node.angle, node.radius);
                const isSelected = node.id === selectedNodeId;
                const isRelated = relatedIds.has(node.id);
                const labelPoint = pointAt(node.angle, node.radius + 24);
                return (
                  <g
                    key={node.id}
                    className={`lo-node ${isSelected ? 'is-selected' : ''} ${isRelated ? 'is-related' : ''}`}
                    role="button"
                    tabIndex={0}
                    aria-label={`Select ${node.label}`}
                    aria-pressed={isSelected}
                    onClick={() => setSelectedNodeId(node.id)}
                    onKeyDown={(event) => {
                      if (event.key === 'Enter' || event.key === ' ') {
                        event.preventDefault();
                        setSelectedNodeId(node.id);
                      }
                    }}
                  >
                    <circle className="lo-node-hit" cx={p.x} cy={p.y} r="25" />
                    <circle className="lo-node-orbit" cx={p.x} cy={p.y} r={isSelected ? 19 : 15} />
                    <circle className="lo-node-core" cx={p.x} cy={p.y} r={isSelected ? 5.5 : 4} />
                    {isSelected && <circle className="lo-node-pulse" cx={p.x} cy={p.y} r="24" />}
                    <text x={labelPoint.x} y={labelPoint.y + (node.angle > 0 && node.angle < 180 ? 5 : -2)} textAnchor="middle" className={`lo-node-label ${isSelected ? 'is-selected' : ''}`}>
                      {node.shortLabel}
                    </text>
                    <title>{node.label}: {node.description}</title>
                  </g>
                );
              })}

              <g className="lo-center-mechanism">
                <circle cx={cx} cy={cy} r="53" className="lo-center-outer" />
                <circle cx={cx} cy={cy} r="43" className="lo-center-inner" />
                <circle cx={cx} cy={cy} r="32" className="lo-center-dotted" />
                <path d="M300 327 C281 316 284 292 300 278 C316 292 319 316 300 327Z" className="lo-seed-shape" />
                <path d="M300 324V337" className="lo-seed-stem" />
                <path d="M299 309 Q286 296 290 289" className="lo-seed-vein" />
                <path d="M301 312 Q314 299 311 291" className="lo-seed-vein" />
                <text x="300" y="356" textAnchor="middle" className="lo-center-caption">LIFE IN TIME</text>
              </g>
            </svg>

            <div className="lo-instrument-annotation lo-annotation-top">
              <span className="lo-annotation-line" />
              <span>CELESTIAL RHYTHM</span>
            </div>
            <div className="lo-instrument-annotation lo-annotation-bottom">
              <span>TERRESTRIAL CONSEQUENCE</span>
              <span className="lo-annotation-line" />
            </div>
            <div className="lo-stage-index">01 <span>—</span> 06</div>
          </div>

          <div className="lo-instrument-footer">
            <div className="lo-legend-item"><span className="lo-legend-dot lo-legend-gold" /> Astronomical / seasonal</div>
            <div className="lo-legend-item"><span className="lo-legend-dot lo-legend-green" /> Biological / environmental</div>
            <div className="lo-legend-item"><span className="lo-legend-dot lo-legend-pale" /> Selected relationship</div>
            <button className="lo-text-button" onClick={() => setPlaying((value) => !value)} aria-pressed={playing}>
              {playing ? <X size={13} /> : <Play size={13} />} {playing ? 'Pause motion' : 'Animate cycles'}
            </button>
            <button className="lo-text-button" onClick={() => { setSelectedNodeId('sowing'); setSelectedSnapshot(1); setMode('cycles'); setShowExploded(false); setPlaying(false); }}>
              <RotateCcw size={13} /> Reset instrument
            </button>
          </div>
        </div>

        <aside className="lo-inspector">
          <div className="lo-inspector-head">
            <div>
              <span className="lo-section-kicker">FIELD OF VIEW</span>
              <h2>{selectedNode.label}</h2>
            </div>
            <span className="lo-inspector-icon">{kindIcon(selectedNode.kind)}</span>
          </div>
          <p className="lo-inspector-desc">{selectedNode.description}</p>
          <div className="lo-evidence-label">
            <span className="lo-evidence-status"><CircleHelp size={13} /> {statusLabel(selectedNode.status)}</span>
            <span>DEMO SIGNAL</span>
          </div>
          <div className="lo-signal-card">
            <div className="lo-signal-value">{selectedNode.valueLabel}</div>
            <div className="lo-signal-sub">No live source is connected</div>
            <div className="lo-signal-rule"><span /></div>
            <p>{selectedNode.detail}</p>
          </div>

          <div className="lo-inspector-section">
            <div className="lo-subheading"><span>CONNECTED RELATIONSHIPS</span><span>{relatedLinks.length.toString().padStart(2, '0')}</span></div>
            {relatedLinks.map((link) => {
              const otherId = link.from === selectedNodeId ? link.to : link.from;
              const other = illustrativeNodes.find((node) => node.id === otherId)!;
              return (
                <button className="lo-relation-row" key={link.id} onClick={() => setSelectedNodeId(otherId)}>
                  <span className="lo-relation-glyph">{kindIcon(other.kind)}</span>
                  <span className="lo-relation-copy"><strong>{link.label}</strong><small>{other.label}</small></span>
                  <ArrowDownRight size={15} className="lo-relation-arrow" />
                </button>
              );
            })}
          </div>

          <div className="lo-inspector-source">
            <div className="lo-source-icon"><CircleHelp size={15} /></div>
            <div><strong>Evidence boundary</strong><p>{selectedNode.sourceLabel}. Connections shown here explain concepts, not measured causality.</p></div>
          </div>
          <button className="lo-primary-link" onClick={openConnectionMode}>
            <Expand size={15} /> Explore how the system connects <ArrowUpRight size={14} />
          </button>
        </aside>
      </section>

      <section className="lo-time-section">
        <div className="lo-time-head">
          <div>
            <span className="lo-section-kicker">THE ARROW OF THE SEASON</span>
            <h2>One season. Many clocks.</h2>
            <p>Advance through a conceptual crop cycle and see how the story changes. No dates or forecasts are being inferred.</p>
          </div>
          <div className="lo-time-controls">
            <button aria-label="Previous season phase" disabled={selectedSnapshot === 0} onClick={() => { setSelectedSnapshot((n) => Math.max(0, n - 1)); setPlaying(false); }}>←</button>
            <button className="lo-play-button" onClick={() => {
              if (selectedSnapshot === illustrativeSnapshots.length - 1) setSelectedSnapshot(0);
              else setSelectedSnapshot((n) => n + 1);
              setPlaying(false);
            }}><Play size={13} fill="currentColor" /> Advance</button>
            <button aria-label="Next season phase" disabled={selectedSnapshot === illustrativeSnapshots.length - 1} onClick={() => { setSelectedSnapshot((n) => Math.min(illustrativeSnapshots.length - 1, n + 1)); setPlaying(false); }}>→</button>
          </div>
        </div>
        <div className="lo-timeline">
          <div className="lo-timeline-rail"><span style={{ width: `${(selectedSnapshot / (illustrativeSnapshots.length - 1)) * 100}%` }} /></div>
          {illustrativeSnapshots.map((phase, index) => (
            <button
              key={phase.id}
              className={`lo-phase ${index === selectedSnapshot ? 'is-active' : ''} ${index < selectedSnapshot ? 'is-past' : ''}`}
              onClick={() => { setSelectedSnapshot(index); setPlaying(false); }}
              aria-current={index === selectedSnapshot ? 'step' : undefined}
            >
              <span className="lo-phase-node">{index < selectedSnapshot ? <CheckCircle2 size={13} /> : <span>{String(index + 1).padStart(2, '0')}</span>}</span>
              <span className="lo-phase-label">{phase.phase}</span>
              <span className="lo-phase-date">{phase.dateLabel}</span>
            </button>
          ))}
        </div>
        <div className="lo-snapshot-card">
          <div className="lo-snapshot-number">{String(selectedSnapshot + 1).padStart(2, '0')}<span> / 05</span></div>
          <div className="lo-snapshot-copy"><span className="lo-section-kicker">{snapshot.phase.toUpperCase()}</span><h3>{snapshot.title}</h3><p>{snapshot.description}</p></div>
          <div className="lo-snapshot-mark"><Sprout size={24} strokeWidth={1.2} /><span>TIME<br />CHANGES<br />EVERYTHING</span></div>
        </div>
      </section>

      <section className="lo-principle-grid">
        <article className="lo-principle">
          <span className="lo-principle-number">01 / CELESTIAL</span>
          <h3>Rhythm</h3>
          <p>Solar geometry and recurring cycles help describe the broad timing context in which local seasons unfold.</p>
        </article>
        <article className="lo-principle">
          <span className="lo-principle-number">02 / BIOLOGICAL</span>
          <h3>Response</h3>
          <p>Genotype and development shape how a living crop experiences the conditions it encounters.</p>
        </article>
        <article className="lo-principle">
          <span className="lo-principle-number">03 / ENVIRONMENTAL</span>
          <h3>Pressure</h3>
          <p>Biotic and abiotic factors change through time; exposure and susceptibility depend on when they intersect.</p>
        </article>
        <article className="lo-principle">
          <span className="lo-principle-number">04 / EVIDENCE</span>
          <h3>Consequence</h3>
          <p>Yield is an outcome of interacting influences, interpreted through observations, methods, and uncertainty.</p>
        </article>
      </section>

      {showExploded && (
        <div className="lo-modal-backdrop" role="presentation" onMouseDown={(event) => { if (event.target === event.currentTarget) setShowExploded(false); }}>
          <section className="lo-exploded-panel" role="dialog" aria-modal="true" aria-labelledby="lo-exploded-title">
            <header><div><span className="lo-section-kicker">EXPLODED VIEW / CAUSAL CAUTION</span><h2 id="lo-exploded-title">See the connections, not just the gears.</h2></div><button className="lo-close-button" onClick={() => setShowExploded(false)} aria-label="Close connections view"><X size={18} /></button></header>
            <p className="lo-exploded-intro">Agricultural outcomes are rarely explained by one variable. These links are an explanatory map of possible relationships, not proof that one event caused another.</p>
            <div className="lo-exploded-chain">
              {illustrativeLinks.map((link, i) => {
                const from = illustrativeNodes.find((node) => node.id === link.from)!;
                const to = illustrativeNodes.find((node) => node.id === link.to)!;
                return (
                  <article className="lo-chain-item" key={link.id}>
                    <div className="lo-chain-index">{String(i + 1).padStart(2, '0')}</div>
                    <div className="lo-chain-nodes">
                      <button onClick={() => { setSelectedNodeId(from.id); setShowExploded(false); }}>{from.label}</button>
                      <ArrowUpRight size={14} />
                      <button onClick={() => { setSelectedNodeId(to.id); setShowExploded(false); }}>{to.label}</button>
                    </div>
                    <p>{link.explanation}</p>
                    <span className="lo-chain-evidence">{statusLabel(link.status)} · evidence not connected</span>
                  </article>
                );
              })}
            </div>
            <footer><span><CircleHelp size={14} /> A relation is not a recommendation.</span><button onClick={() => setShowExploded(false)}>Return to instrument</button></footer>
          </section>
        </div>
      )}

      <footer className="lo-page-footer">
        <div><span className="lo-footer-emblem"><Sun size={17} /></span><span>BIJMANTRA <small>ONE SEED. INFINITE WORLDS.</small></span></div>
        <p>Concept study · All displayed signals are illustrative · No live agronomic source connected</p>
      </footer>
    </main>
  );
}
