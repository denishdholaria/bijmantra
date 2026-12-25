/**
 * Local-only Trait Dictionary Template v5.2 preflight.
 * No macros execute, no source rows are sent to the backend, and no trait,
 * method, scale, or variable is registered by this page.
 */
import { useMemo, useState, type ChangeEvent } from 'react';
import { Link } from 'react-router-dom';
import { readSheet } from 'read-excel-file/browser';
import { Button } from '@/components/ui/button';
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from '@/components/ui/card';
import { Input } from '@/components/ui/input';
import { Badge } from '@/components/ui/badge';
import { Label } from '@/components/ui/label';
import { validateTraitDictionary, type Cell, type Report, type Finding } from '../../data/traitDictionaryQc';
import { candidateFromTDRow } from '../../data/traitDictionaryCandidate';

const MAX_BYTES = 10 * 1024 * 1024;

function toCsvCell(value: string | number): string {
  const text = String(value);
  // Prevent spreadsheet formula execution when CSV findings contain a source label.
  const safe = /^[\s]*[=+@\-\t\r]/.test(text) ? "'" + text : text;
  return '"' + safe.replace(/"/g, '""') + '"';
}
function downloadReport(findings: Finding[]): void {
  const columns = ['Row', 'Column', 'Severity', 'Rule', 'Finding'];
  const lines = [columns, ...findings.map(f =>
    [f.row, f.column, f.severity, f.rule, f.message])];
  const csv = lines.map(row => row.map(toCsvCell).join(',')).join('\r\n');
  const url = URL.createObjectURL(new Blob(['\uFEFF', csv], { type: 'text/csv;charset=utf-8' }));
  try {
    const a = document.createElement('a');
    a.href = url;
    a.download = 'trait-dictionary-quality-report.csv';
    document.body.appendChild(a);
    a.click();
    a.remove();
  } finally {
    URL.revokeObjectURL(url);
  }
}

export function TraitDictionaryPreview() {
  const [report, setReport] = useState<Report | null>(null);
  const [fileName, setFileName] = useState('');
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState('');
  const [filter, setFilter] = useState<'all' | 'error' | 'warning'>('all');
  const [rows, setRows] = useState<Cell[][]>([]);
  const [fileIsMacroEnabled, setFileIsMacroEnabled] = useState(false);

  const findings = useMemo(
    () => report?.findings.filter(f => filter === 'all' || f.severity === filter) ?? [],
    [filter, report],
  );
  const preview = useMemo(() => {
    if (rows.length < 2) return [];
    const headers = rows[0].map(c => String(c ?? '').trim());
    const keys = ['Variable name', 'Variable label', 'Trait name', 'Method class', 'Scale class'];
    const positions = keys.map(k => headers.indexOf(k));
    return rows.slice(1).map((r, i) => ({
      row: i + 2,
      values: positions.map(index => index < 0 ? '' : String(r[index] ?? '').trim()),
      candidate: candidateFromTDRow(headers, r, i + 2),
    })).filter(item => item.values.some(Boolean)).slice(0, 50);
  }, [rows]);

  const onFile = async (event: ChangeEvent<HTMLInputElement>) => {
    const input = event.currentTarget;
    const file = input.files?.[0];
    if (!file) return;
    setError('');
    setReport(null);
    setRows([]);
    setFileName(file.name);
    setFileIsMacroEnabled(file.name.toLowerCase().endsWith('.xlsm'));
    setFilter('all');
    if (!/\.(xlsx|xlsm)$/i.test(file.name)) {
      setError('Choose a .xlsx or .xlsm workbook.');
      return;
    }
    if (file.size > MAX_BYTES) {
      setError('Workbooks larger than 10 megabytes must be checked outside this browser preview.');
      return;
    }
    setBusy(true);
    try {
      // The package reads the OOXML worksheet only; Excel macro code is not run.
      // Preserve source spaces: the reader trims cells by default and would
      // otherwise hide actual TrimFormat findings from the researcher.
      const data = await readSheet(file, 'Template for submission', { trim: false });
      const parsedRows = data as Cell[][];
      const result = validateTraitDictionary(parsedRows);
      setRows(parsedRows);
      setReport(result);
    } catch (cause) {
      setError(cause instanceof Error ? cause.message : 'Could not read the Trait Dictionary worksheet.');
    } finally {
      setBusy(false);
      input.value = '';
    }
  };

  return (
    <div className="max-w-6xl mx-auto space-y-6 animate-fade-in">
      <div className="flex flex-wrap items-start justify-between gap-3">
        <div>
          <h1 className="text-2xl lg:text-3xl font-bold">Trait Dictionary quality preview</h1>
          <p className="text-muted-foreground mt-1">
            Crop Ontology template version 5.2, checked using the 2024 curation guidelines.
          </p>
        </div>
        <Button asChild variant="outline"><Link to="/variables">Back to variables</Link></Button>
      </div>

      <Card>
        <CardHeader>
          <CardTitle>1. Select a Trait Dictionary</CardTitle>
          <CardDescription>
            Your workbook is read in this browser. Nothing is registered or uploaded to BijMantra.
            Existing Excel macros are not executed.
          </CardDescription>
        </CardHeader>
        <CardContent className="space-y-3">
          <Label htmlFor="trait-dictionary-file">Excel template (.xlsx or .xlsm)</Label>
          <Input id="trait-dictionary-file" type="file" accept=".xlsx,.xlsm" onChange={onFile} disabled={busy} />
          {busy && <p role="status" className="text-sm text-muted-foreground">Reading workbook and checking definitions…</p>}
          {error && <p role="alert" className="text-sm text-destructive">{error}</p>}
          {fileName && <p className="text-sm text-muted-foreground">
            Selected: {fileName} {fileIsMacroEnabled ? '— macro-enabled file (macros not executed)' : ''}
          </p>}
        </CardContent>
      </Card>

      {report && (
        <>
          <Card>
            <CardHeader>
              <div className="flex items-center justify-between flex-wrap gap-2">
                <div>
                  <CardTitle>2. Quality findings</CardTitle>
                  <CardDescription>
                    This is a preliminary quality screen, not the official workbook macro test or
                    an approval to publish terminology.
                  </CardDescription>
                </div>
                <Button variant="outline" size="sm" onClick={() => downloadReport(report.findings)}
                  disabled={report.findings.length === 0}>
                  Export findings as CSV
                </Button>
              </div>
            </CardHeader>
            <CardContent className="space-y-4">
              <div className="grid grid-cols-2 md:grid-cols-4 gap-3 text-sm">
                <div className="border rounded-md p-3"><p className="text-muted-foreground">Rows checked</p><p className="text-xl font-semibold">{report.inspectedRows}</p></div>
                <div className="border rounded-md p-3"><p className="text-muted-foreground">Errors</p><p className="text-xl font-semibold">{report.errors}</p></div>
                <div className="border rounded-md p-3"><p className="text-muted-foreground">Warnings</p><p className="text-xl font-semibold">{report.warnings}</p></div>
                <div className="border rounded-md p-3"><p className="text-muted-foreground">Assessment</p>
                  <p className="font-semibold">{report.status.replaceAll('_', ' ')}</p></div>
              </div>
              <p role="status" className="text-sm">
                {report.errors > 0
                  ? 'Correct the errors in the source workbook before considering a registration.'
                  : 'No blocking issues in these implemented checks. Human review is still required.'}
                {report.truncatedFindings ? ' Only the first 1,000 findings are shown.' : ''}
              </p>
              <div className="flex gap-2" aria-label="Filter findings">
                {(['all', 'error', 'warning'] as const).map(option => (
                  <Button key={option} size="sm" variant={filter === option ? 'default' : 'outline'}
                    onClick={() => setFilter(option)}>{option === 'all' ? 'All' : option === 'error' ? 'Errors' : 'Warnings'}</Button>
                ))}
              </div>
              {findings.length === 0 ? (
                <p className="text-sm text-muted-foreground">No findings in this filter.</p>
              ) : (
                <div className="max-h-[440px] overflow-auto border rounded-md">
                  <table className="w-full text-sm">
                    <thead className="sticky top-0 bg-background border-b">
                      <tr><th className="text-left p-2">Row</th><th className="text-left p-2">Column</th>
                        <th className="text-left p-2">Severity</th><th className="text-left p-2">Rule</th>
                        <th className="text-left p-2">Finding</th></tr>
                    </thead>
                    <tbody className="divide-y">
                      {findings.map((finding, i) => (
                        <tr key={i}>
                          <td className="p-2">{finding.row}</td>
                          <td className="p-2">{finding.column || 'Workbook'}</td>
                          <td className="p-2"><Badge variant={finding.severity === 'error' ? 'destructive' : 'outline'}>{finding.severity}</Badge></td>
                          <td className="p-2 font-mono text-xs">{finding.rule}</td>
                          <td className="p-2">{finding.message}</td>
                        </tr>
                      ))}
                    </tbody>
                  </table>
                </div>
              )}
            </CardContent>
          </Card>

          <Card>
            <CardHeader>
              <CardTitle>3. Variable sample</CardTitle>
              <CardDescription>First 50 populated rows. Prepare one reviewed candidate at a time; no records are created here.</CardDescription>
            </CardHeader>
            <CardContent className="overflow-x-auto">
              <table className="w-full text-sm">
                <thead><tr>{['Row', 'Variable', 'Label', 'Trait', 'Method class', 'Scale', 'Action'].map(x =>
                  <th key={x} className="border-b p-2 text-left">{x}</th>)}</tr></thead>
                <tbody className="divide-y">{preview.map(item => (
                  <tr key={item.row}><td className="p-2">{item.row}</td>{item.values.map((value, i) =>
                    <td key={i} className="p-2">{value || '—'}</td>)}
                    <td className="p-2">
                      {report.status === 'ready_for_review' && item.candidate ? (
                        <Button asChild size="sm" variant="outline">
                          <Link to="/variables" state={item.candidate}
                            aria-label={`Prepare variable from worksheet row ${item.row}`}>Prepare draft</Link>
                        </Button>
                      ) : (
                        <span className="text-xs text-muted-foreground">Resolve errors or incomplete fields</span>
                      )}
                    </td>
                  </tr>
                ))}</tbody>
              </table>
            </CardContent>
          </Card>
        </>
      )}
    </div>
  );
}
