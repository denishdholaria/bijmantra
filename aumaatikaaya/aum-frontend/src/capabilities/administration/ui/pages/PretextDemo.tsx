import { useState, useEffect, useRef } from 'react';
import { prepare, layout, type PreparedText } from '@chenglou/pretext';
import './PretextDemo.css';

interface LayoutResult {
  lineCount: number;
  height: number;
}

export const PretextDemo: React.FC = () => {
  const [text, setText] = useState('BijMantra');
  const [fontFamily, setFontFamily] = useState('system-ui, sans-serif');
  const [fontSize, setFontSize] = useState(16);
  const [fontWeight, setFontWeight] = useState('normal');
  const [layoutResult, setLayoutResult] = useState<LayoutResult | null>(null);
  const [preparedText, setPreparedText] = useState<PreparedText | null>(null);
  const [logs, setLogs] = useState<string[]>([]);
  const canvasRef = useRef<HTMLCanvasElement>(null);
  const ctxRef = useRef<CanvasRenderingContext2D | null>(null);

  const addLog = (msg: string) => {
    setLogs(prev => [`[${new Date().toLocaleTimeString()}] ${msg}`, ...prev.slice(0, 49)]);
  };

  // Initialize canvas for ctx.measureText comparison
  useEffect(() => {
    if (canvasRef.current) {
      ctxRef.current = canvasRef.current.getContext('2d');
    }
  }, []);

  // Test prepare + layout API
  const testPrepareLayout = () => {
    try {
      const font = `${fontWeight} ${fontSize}px ${fontFamily}`;
      const prepared = prepare(text, font);
      setPreparedText(prepared);
      const result = layout(prepared, Infinity, fontSize * 1.2);
      setLayoutResult(result);
      addLog(`Prepare+Layout: lines=${result.lineCount}, height=${result.height.toFixed(2)}`);
    } catch (e) {
      addLog(`Prepare+Layout error: ${e}`);
    }
  };

  // Test canvas measureText for comparison
  const testCanvas = () => {
    if (!ctxRef.current) return;
    const font = `${fontWeight} ${fontSize}px ${fontFamily}`;
    ctxRef.current.font = font;
    const metrics = ctxRef.current.measureText(text);
    addLog(`Canvas: width=${metrics.width.toFixed(2)}, height=~${fontSize * 1.2} (estimated)`);
  };

  // Test with different maxWidth
  const testWithMaxWidth = () => {
    try {
      const font = `${fontWeight} ${fontSize}px ${fontFamily}`;
      const prepared = prepare(text, font);
      const result = layout(prepared, 200, fontSize * 1.2);
      addLog(`Layout with maxWidth=200: lines=${result.lineCount}, height=${result.height.toFixed(2)}`);
    } catch (e) {
      addLog(`Layout with maxWidth error: ${e}`);
    }
  };

  // Test long text wrapping
  const testLongText = () => {
    try {
      const longText = 'BijMantra is a platform for biometric data annotation and analysis. '.repeat(3);
      const font = `${fontWeight} ${fontSize}px ${fontFamily}`;
      const prepared = prepare(longText, font);
      const result = layout(prepared, 300, fontSize * 1.2);
      addLog(`Long text (maxWidth=300): lines=${result.lineCount}, height=${result.height.toFixed(2)}`);
    } catch (e) {
      addLog(`Long text error: ${e}`);
    }
  };

  return (
    <div className="pretext-demo">
      <h1>Pretext Text Measurement Demo</h1>
      <p className="description">
        This demo shows the Pretext library API used in BiometricImageAnnotator and ManhattanPlotViewer.
      </p>

      <div className="controls">
        <div className="control-group">
          <label>Text:</label>
          <input
            type="text"
            value={text}
            onChange={(e) => setText(e.target.value)}
            placeholder="Enter text to measure"
          />
        </div>

        <div className="control-group">
          <label>Font Family:</label>
          <select value={fontFamily} onChange={(e) => setFontFamily(e.target.value)}>
            <option value="system-ui, sans-serif">System UI</option>
            <option value="monospace">Monospace</option>
            <option value="serif">Serif</option>
            <option value="sans-serif">Sans-serif</option>
            <option value="'Courier New', monospace">Courier New</option>
            <option value="'Georgia', serif">Georgia</option>
          </select>
        </div>

        <div className="control-group">
          <label>Font Size: {fontSize}px</label>
          <input
            type="range"
            min="8"
            max="72"
            value={fontSize}
            onChange={(e) => setFontSize(Number(e.target.value))}
          />
        </div>

        <div className="control-group">
          <label>Font Weight:</label>
          <select value={fontWeight} onChange={(e) => setFontWeight(e.target.value)}>
            <option value="normal">Normal</option>
            <option value="bold">Bold</option>
            <option value="500">Medium (500)</option>
            <option value="600">Semi-bold (600)</option>
          </select>
        </div>
      </div>

      <div className="buttons">
        <button onClick={testPrepareLayout}>Test prepare() + layout()</button>
        <button onClick={testCanvas}>Test Canvas measureText</button>
        <button onClick={testWithMaxWidth}>Test with maxWidth=200</button>
        <button onClick={testLongText}>Test Long Text Wrapping</button>
        <button onClick={() => setLogs([])}>Clear Logs</button>
      </div>

      <div className="results">
        <div className="result-card">
          <h3>prepare() + layout() Result</h3>
          {layoutResult && (
            <>
              <p>Line Count: {layoutResult.lineCount}</p>
              <p>Height: {layoutResult.height.toFixed(2)}px</p>
            </>
          )}
          {preparedText && (
            <p className="cached">Prepared text cached: Yes</p>
          )}
        </div>

        <div className="result-card">
          <h3>How it works</h3>
          <pre>{`const font = \`${fontWeight} ${fontSize}px ${fontFamily}\`;
const prepared = prepare(text, font);
const result = layout(prepared, Infinity, fontSize * 1.2);
// result.lineCount, result.height`}</pre>
        </div>
      </div>

      <canvas ref={canvasRef} width={400} height={100} style={{ display: 'none' }} />

      <div className="logs">
        <h3>Logs</h3>
        <pre>{logs.join('\n')}</pre>
      </div>

      <div className="explanation">
        <h3>Why Pretext in BijMantra?</h3>
        <ul>
          <li><strong>Accurate line metrics:</strong> Returns actual line count and height, not just width</li>
          <li><strong>Caching:</strong> <code>prepare()</code> creates a reusable <code>PreparedText</code> for repeated layouts</li>
          <li><strong>Line wrapping:</strong> <code>layout(prepared, maxWidth, lineHeight)</code> handles text wrapping</li>
          <li><strong>No DOM reflow:</strong> Works off-screen without creating DOM elements</li>
        </ul>
        <p>
          In <code>BiometricImageAnnotator</code>, Pretext replaces <code>ctx.measureText()</code> + hardcoded height
          with accurate font metrics via <code>prepare(label, font)</code> + <code>layout(prepared, Infinity, lineHeight)</code>.
        </p>
        <p>
          In <code>ManhattanPlotViewer</code>, it enables dynamic Y-axis padding based on actual label widths
          instead of hardcoded 60px, using the same prepare+layout pattern.
        </p>
      </div>
    </div>
  );
};

export default PretextDemo;