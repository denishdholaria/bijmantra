/**
 * Offline Data Entry for Seed Bank
 * 
 * Allows field workers to collect accession data without internet connectivity.
 * Data is stored locally in browser storage and synced when back online.
 */

import { useState, useEffect } from 'react';
import { Card, CardContent, CardHeader, CardTitle, CardDescription } from '@/components/ui/card';
import { Button } from '@/components/ui/button';
import { Input } from '@/components/ui/input';
import { Label } from '@/components/ui/label';
import { Textarea } from '@/components/ui/textarea';
import { Badge } from '@/components/ui/badge';
import { Tabs, TabsContent, TabsList, TabsTrigger } from '@/components/ui/tabs';
import {
  Select,
  SelectContent,
  SelectItem,
  SelectTrigger,
  SelectValue,
} from '@/components/ui/select';
import {
  Dialog,
  DialogContent,
  DialogHeader,
  DialogDescription,
  DialogTitle,
  DialogTrigger,
  DialogFooter,
} from '@/components/ui/dialog';
import {
  WifiOff,
  Wifi,
  Plus,
  Save,
  Upload,
  Trash2,
  MapPin,
  CheckCircle,
  AlertCircle,
  Clock,
  Leaf,
  RefreshCw,
} from 'lucide-react';
import { useToast } from '@/shared/hooks/use-toast';
import { useAuthStore } from '@/platform/auth/auth'
import { Link } from 'react-router-dom'
import { useQueryClient } from '@tanstack/react-query'
import { accessionCatalog, accessionCatalogKey, type FieldCollection } from '../../data/accessionCatalog'

interface OfflineAccessionDraft extends FieldCollection {
  accessionId?: string
  status: 'draft' | 'pending' | 'synced' | 'error';
  createdAt: string;
  syncedAt: string | null;
  errorMessage: string | null;
}


function draftKey(user: ReturnType<typeof useAuthStore.getState>['user']) {
  return user?.tenant_id ? 'bijmantra_offline_accessions:' + JSON.stringify([user.tenant_id, user.organization_id, user.id]) : null
}

export function OfflineDataEntry() {
  const storageKey = useAuthStore(state => draftKey(state.user))
  if (!storageKey) return <p role="alert">Sign in to an active organization to open your field drafts.</p>
  return <CollectionForm key={storageKey} storageKey={storageKey} />
}

function CollectionForm({ storageKey }: { storageKey: string }) {
  const query = useQueryClient()
  const { toast } = useToast();
  const [isOnline, setIsOnline] = useState(navigator.onLine);
  const [initialDrafts] = useState<OfflineAccessionDraft[] | null>(() => {
    try {
      const stored = localStorage.getItem(storageKey)
      const rows = stored === null ? [] : JSON.parse(stored)
      return Array.isArray(rows) && rows.every(row => typeof row?.id === 'string') ? rows : null
    } catch {
      return null
    }
  })
  const [entries, setEntries] = useState<OfflineAccessionDraft[]>(initialDrafts ?? [])
  const [showForm, setShowForm] = useState(false);
  const [syncing, setSyncing] = useState(false);
  const [currentEntry, setCurrentEntry] = useState<Partial<OfflineAccessionDraft>>({
    genus: '',
    species: '',
    commonName: '',
    origin: '',
    collectionDate: new Date().toISOString().split('T')[0],
    collectorName: '',
    latitude: null,
    longitude: null,
    altitude: null,
    habitat: '',
    sampleType: 'seed',
    seedCount: null,
    notes: '',
  });

  // Monitor online status
  useEffect(() => {
    const handleOnline = () => setIsOnline(true);
    const handleOffline = () => setIsOnline(false);
    
    window.addEventListener('online', handleOnline);
    window.addEventListener('offline', handleOffline);
    
    return () => {
      window.removeEventListener('online', handleOnline);
      window.removeEventListener('offline', handleOffline);
    };
  }, []);

  // Save entries to localStorage
  const saveEntries = (newEntries: OfflineAccessionDraft[]) => {
    try {
      localStorage.setItem(storageKey, JSON.stringify(newEntries))
      setEntries(newEntries)
      return true
    } catch {
      toast({ title: 'Unable to save on this device. Check browser storage and retry.', variant: 'destructive' })
      return false
    }
  };

  // Generate accession number using crypto for secure randomness
  const generateAccessionNumber = () => {
    const date = new Date();
    const year = date.getFullYear();
    return 'OFF-' + year + '-' + crypto.randomUUID().slice(0, 12);
  };


  // Get current GPS location
  const getCurrentLocation = () => {
    if ('geolocation' in navigator) {
      navigator.geolocation.getCurrentPosition(
        (position) => {
          setCurrentEntry(prev => ({
            ...prev,
            latitude: Math.round(position.coords.latitude * 1000000) / 1000000,
            longitude: Math.round(position.coords.longitude * 1000000) / 1000000,
            altitude: position.coords.altitude != null ? Math.round(position.coords.altitude) : null,
          }));
        },
        (error) => {
          console.error('GPS error:', error);
          toast({
            title: 'Location unavailable',
            description: 'Unable to get GPS location. Please enter coordinates manually.',
            variant: 'destructive',
          });
        },
        { enableHighAccuracy: true, timeout: 10000 }
      );
    } else {
      toast({
        title: 'Location unavailable',
        description: 'GPS is not available on this device.',
        variant: 'destructive',
      });
    }
  };

  // Save new entry
  const handleSaveEntry = () => {
    const { latitude, longitude, seedCount } = currentEntry
    if (!currentEntry.genus?.trim() || !currentEntry.species?.trim() || !currentEntry.origin?.trim() || (latitude == null) !== (longitude == null) || Math.abs(latitude ?? 0) > 90 || Math.abs(longitude ?? 0) > 180 ||
        !Number.isInteger(seedCount ?? 0) || (seedCount ?? 0) < 0 || !currentEntry.collectionDate) {
      toast({ title: 'Check genus, species, origin, date, paired coordinates and whole seed count.', variant: 'destructive' })
      return
    }
    const newEntry: OfflineAccessionDraft = {
      id: crypto.randomUUID(),
      accessionNumber: generateAccessionNumber(),
      genus: currentEntry.genus || '',
      species: currentEntry.species || '',
      commonName: currentEntry.commonName || '',
      origin: currentEntry.origin || '',
      collectionDate: currentEntry.collectionDate || new Date().toISOString().split('T')[0],
      collectorName: currentEntry.collectorName || '',
      latitude: currentEntry.latitude ?? null,
      longitude: currentEntry.longitude ?? null,
      altitude: currentEntry.altitude ?? null,
      habitat: currentEntry.habitat || '',
      sampleType: currentEntry.sampleType || 'seed',
      seedCount: currentEntry.seedCount ?? null,
      notes: currentEntry.notes || '',
      status: 'draft',
      createdAt: new Date().toISOString(),
      syncedAt: null,
      errorMessage: null,
    };

    if (!saveEntries([newEntry, ...entries])) return
    setShowForm(false);
    resetForm();
  };

  const resetForm = () => {
    setCurrentEntry({
      genus: '',
      species: '',
      commonName: '',
      origin: '',
      collectionDate: new Date().toISOString().split('T')[0],
      collectorName: '',
      latitude: null,
      longitude: null,
      altitude: null,
      habitat: '',
      sampleType: 'seed',
      seedCount: null,
      notes: '',
    });
  };


  // Delete entry
  const handleDeleteEntry = (id: string) => {
    const updated = entries.filter(e => e.id !== id);
    saveEntries(updated);
  };

  // Mark entry as pending sync
  const markForSync = (id: string) => {
    const updated = entries.map(e => 
      e.id === id ? { ...e, status: 'pending' as const } : e
    );
    saveEntries(updated);
  };

  // Sync all pending entries
  const syncEntries = async () => {
    if (!isOnline) {
      toast({
        title: 'Offline',
        description: 'Connect to the internet to sync pending entries.',
        variant: 'destructive',
      });
      return;
    }

    setSyncing(true);
    const pendingEntries = entries.filter(e => e.status === 'pending');
    let updatedEntries = [...entries];
    
    for (const entry of pendingEntries) {
      try {
        if (draftKey(useAuthStore.getState().user) !== storageKey) return
        const receipt = await accessionCatalog.syncCollection(entry)
        updatedEntries = updatedEntries.map(e =>
          e.id === entry.id
            ? { ...e, status: 'synced' as const, accessionId: receipt.accession_id,
                syncedAt: new Date(receipt.recorded_at_ms).toISOString(), errorMessage: null }
            : e
        )
        if (!saveEntries(updatedEntries)) { setSyncing(false); return }
        void query.invalidateQueries({ queryKey: accessionCatalogKey })
      } catch (err) {
        const message = err instanceof Error ? err.message : String(err);
        updatedEntries = updatedEntries.map(e =>
          e.id === entry.id
            ? { ...e, status: 'error' as const, errorMessage: message }
            : e
        );
        saveEntries(updatedEntries);
      }
    }

    setSyncing(false);

    const syncedNow = updatedEntries.filter(e => e.status === 'synced').length - syncedCount;
    const syncErrors = updatedEntries.filter(e => e.status === 'error').length;

    toast({
      title: syncErrors > 0 ? 'Sync completed with issues' : 'Sync completed',
      description: syncErrors > 0
        ? `${syncedNow} entries synced. ${syncErrors} entries still need attention.`
        : `${syncedNow} entries synced successfully.`,
      variant: syncErrors > 0 ? 'destructive' : 'default',
    });
  };

  const getStatusBadge = (status: OfflineAccessionDraft['status']) => {
    switch (status) {
      case 'draft': return <Badge variant="secondary"><Clock className="h-3 w-3 mr-1" />Draft</Badge>;
      case 'pending': return <Badge className="bg-blue-100 text-blue-800"><Upload className="h-3 w-3 mr-1" />Pending</Badge>;
      case 'synced': return <Badge className="bg-green-100 text-green-800"><CheckCircle className="h-3 w-3 mr-1" />Synced</Badge>;
      case 'error': return <Badge className="bg-red-100 text-red-800"><AlertCircle className="h-3 w-3 mr-1" />Error</Badge>;
    }
  };

  const draftCount = entries.filter(e => e.status === 'draft').length;
  const pendingCount = entries.filter(e => e.status === 'pending').length;
  const syncedCount = entries.filter(e => e.status === 'synced').length;
  const errorCount = entries.filter(e => e.status === 'error').length;


  if (!initialDrafts) return <p role="alert">Unable to read field drafts on this device. Existing drafts have been left untouched. Check browser storage and reload.</p>

  return (
    <div className="p-6 space-y-6">
      {/* Header */}
      <div className="flex items-center justify-between">
        <div>
          <h1 className="text-2xl font-bold flex items-center gap-2">
            <Leaf className="h-6 w-6" />
            Offline Data Entry
          </h1>
          <p className="text-muted-foreground">
            Drafts stay in this browser until Sync Now saves them to your organization. Collection counts do not adjust seed stock.
          </p>
        </div>
        <div className="flex items-center gap-3">
          <Badge variant={isOnline ? 'default' : 'secondary'} className="gap-1">
            {isOnline ? <Wifi className="h-3 w-3" /> : <WifiOff className="h-3 w-3" />}
            {isOnline ? 'Online' : 'Offline'}
          </Badge>
          <Dialog open={showForm} onOpenChange={setShowForm}>
            <DialogTrigger asChild>
              <Button disabled={syncing}>
                <Plus className="h-4 w-4 mr-2" />
                New Collection
              </Button>
            </DialogTrigger>
            <DialogContent className="max-w-2xl max-h-[90vh] overflow-y-auto">
              <DialogHeader>
                <DialogTitle>New Accession Collection</DialogTitle>
                <DialogDescription>
                  Capture accession details locally and sync them to the seed bank when connectivity is available.
                </DialogDescription>
              </DialogHeader>
              <div className="grid gap-4 py-4">
                {/* Taxonomy */}
                <div className="grid grid-cols-2 gap-4">
                  <div className="space-y-2">
                    <Label htmlFor="genus">Genus *</Label>
                    <Input
                      id="genus"
                      value={currentEntry.genus}
                      onChange={(e) => setCurrentEntry(prev => ({ ...prev, genus: e.target.value }))}
                      placeholder="e.g., Oryza"
                    />
                  </div>
                  <div className="space-y-2">
                    <Label htmlFor="species">Species *</Label>
                    <Input
                      id="species"
                      value={currentEntry.species}
                      onChange={(e) => setCurrentEntry(prev => ({ ...prev, species: e.target.value }))}
                      placeholder="e.g., sativa"
                    />
                  </div>
                </div>
                <div className="space-y-2">
                  <Label htmlFor="commonName">Common Name</Label>
                  <Input
                    id="commonName"
                    value={currentEntry.commonName}
                    onChange={(e) => setCurrentEntry(prev => ({ ...prev, commonName: e.target.value }))}
                    placeholder="e.g., Rice"
                  />
                </div>
                <div className="space-y-2">
                  <Label htmlFor="origin">Country of Origin *</Label>
                  <Input
                    id="origin"
                    value={currentEntry.origin}
                    onChange={(e) => setCurrentEntry(prev => ({ ...prev, origin: e.target.value }))}
                    placeholder="e.g., India"
                  />
                </div>

                {/* Collection Info */}
                <div className="grid grid-cols-2 gap-4">
                  <div className="space-y-2">
                    <Label htmlFor="collectionDate">Collection Date *</Label>
                    <Input
                      id="collectionDate"
                      type="date"
                      value={currentEntry.collectionDate}
                      onChange={(e) => setCurrentEntry(prev => ({ ...prev, collectionDate: e.target.value }))}
                    />
                  </div>
                  <div className="space-y-2">
                    <Label htmlFor="collectorName">Collector Name *</Label>
                    <Input
                      id="collectorName"
                      value={currentEntry.collectorName}
                      onChange={(e) => setCurrentEntry(prev => ({ ...prev, collectorName: e.target.value }))}
                      placeholder="Your name"
                    />
                  </div>
                </div>


                {/* GPS Location */}
                <div className="space-y-2">
                  <div className="flex items-center justify-between">
                    <Label>GPS Location</Label>
                    <Button type="button" variant="outline" size="sm" onClick={getCurrentLocation}>
                      <MapPin className="h-4 w-4 mr-1" />
                      Get Current Location
                    </Button>
                  </div>
                  <div className="grid grid-cols-3 gap-2">
                    <div>
                      <Label className="text-xs">Latitude</Label>
                      <Input
                        type="number"
                        step="0.000001"
                        value={currentEntry.latitude ?? ''}
                        onChange={(e) => setCurrentEntry(prev => ({ ...prev, latitude: e.target.value === '' ? null : Number(e.target.value) }))}
                        placeholder="0.000000"
                      />
                    </div>
                    <div>
                      <Label className="text-xs">Longitude</Label>
                      <Input
                        type="number"
                        step="0.000001"
                        value={currentEntry.longitude ?? ''}
                        onChange={(e) => setCurrentEntry(prev => ({ ...prev, longitude: e.target.value === '' ? null : Number(e.target.value) }))}
                        placeholder="0.000000"
                      />
                    </div>
                    <div>
                      <Label className="text-xs">Altitude (m)</Label>
                      <Input
                        type="number"
                        value={currentEntry.altitude ?? ''}
                        onChange={(e) => setCurrentEntry(prev => ({ ...prev, altitude: e.target.value === '' ? null : Number(e.target.value) }))}
                        placeholder="0"
                      />
                    </div>
                  </div>
                </div>

                {/* Sample Info */}
                <div className="grid grid-cols-2 gap-4">
                  <div className="space-y-2">
                    <Label htmlFor="sampleType">Sample Type</Label>
                    <Select
                      value={currentEntry.sampleType}
                      onValueChange={(value) => setCurrentEntry(prev => ({ ...prev, sampleType: value }))}
                    >
                      <SelectTrigger>
                        <SelectValue />
                      </SelectTrigger>
                      <SelectContent>
                        <SelectItem value="seed">Seed</SelectItem>
                        <SelectItem value="cutting">Cutting</SelectItem>
                        <SelectItem value="tissue">Tissue</SelectItem>
                        <SelectItem value="pollen">Pollen</SelectItem>
                        <SelectItem value="dna">DNA</SelectItem>
                      </SelectContent>
                    </Select>
                  </div>
                  <div className="space-y-2">
                    <Label htmlFor="seedCount">Seed/Sample Count</Label>
                    <Input
                      id="seedCount"
                      type="number"
                      value={currentEntry.seedCount ?? ''}
                      onChange={(e) => setCurrentEntry(prev => ({ ...prev, seedCount: e.target.value === '' ? null : Number(e.target.value) }))}
                      placeholder="Number of seeds"
                    />
                  </div>
                </div>

                <div className="space-y-2">
                  <Label htmlFor="habitat">Habitat Description</Label>
                  <Textarea
                    id="habitat"
                    value={currentEntry.habitat}
                    onChange={(e) => setCurrentEntry(prev => ({ ...prev, habitat: e.target.value }))}
                    placeholder="Describe the collection site..."
                    rows={2}
                  />
                </div>

                <div className="space-y-2">
                  <Label htmlFor="notes">Additional Notes</Label>
                  <Textarea
                    id="notes"
                    value={currentEntry.notes}
                    onChange={(e) => setCurrentEntry(prev => ({ ...prev, notes: e.target.value }))}
                    placeholder="Any other observations..."
                    rows={2}
                  />
                </div>
              </div>
              <DialogFooter>
                <Button variant="outline" onClick={() => setShowForm(false)}>Cancel</Button>
                <Button onClick={handleSaveEntry} disabled={!currentEntry.genus || !currentEntry.species || !currentEntry.origin}>
                  <Save className="h-4 w-4 mr-2" />
                  Save Locally
                </Button>
              </DialogFooter>
            </DialogContent>
          </Dialog>
        </div>
      </div>


      {/* Stats Cards */}
      <div className="grid grid-cols-2 md:grid-cols-4 gap-4">
        <Card>
          <CardContent className="p-4 text-center">
            <p className="text-3xl font-bold">{entries.length}</p>
            <p className="text-sm text-muted-foreground">Total Entries</p>
          </CardContent>
        </Card>
        <Card>
          <CardContent className="p-4 text-center">
            <p className="text-3xl font-bold text-gray-600">{draftCount}</p>
            <p className="text-sm text-muted-foreground">Drafts</p>
          </CardContent>
        </Card>
        <Card>
          <CardContent className="p-4 text-center">
            <p className="text-3xl font-bold text-blue-600">{pendingCount}</p>
            <p className="text-sm text-muted-foreground">Pending Sync</p>
          </CardContent>
        </Card>
        <Card>
          <CardContent className="p-4 text-center">
            <p className="text-3xl font-bold text-green-600">{syncedCount}</p>
            <p className="text-sm text-muted-foreground">Synced</p>
          </CardContent>
        </Card>
      </div>

      {/* Sync Button */}
      {pendingCount > 0 && (
        <Card className="border-blue-200 bg-blue-50">
          <CardContent className="p-4 flex items-center justify-between">
            <div>
              <p className="font-medium">{pendingCount} entries ready to sync</p>
              <p className="text-sm text-muted-foreground">
                {isOnline ? 'Click sync to upload to server' : 'Connect to internet to sync'}
              </p>
            </div>
            <Button onClick={syncEntries} disabled={!isOnline || syncing}>
              <RefreshCw className={`h-4 w-4 mr-2 ${syncing ? 'animate-spin' : ''}`} />
              {syncing ? 'Syncing...' : 'Sync Now'}
            </Button>
          </CardContent>
        </Card>
      )}

      {/* Entries List */}
      <Tabs defaultValue="all">
        <TabsList>
          <TabsTrigger value="all">All ({entries.length})</TabsTrigger>
          <TabsTrigger value="draft">Drafts ({draftCount})</TabsTrigger>
          <TabsTrigger value="pending">Pending ({pendingCount})</TabsTrigger>
          <TabsTrigger value="synced">Synced ({syncedCount})</TabsTrigger>
          {errorCount > 0 && <TabsTrigger value="error">Errors ({errorCount})</TabsTrigger>}
        </TabsList>

        {['all', 'draft', 'pending', 'synced', 'error'].map(tab => (
          <TabsContent key={tab} value={tab}>
            <Card>
              <CardHeader>
                <CardTitle>Collected Accessions</CardTitle>
                <CardDescription>
                  {tab === 'all' && 'All offline collected accessions'}
                  {tab === 'draft' && 'Entries saved locally, not yet marked for sync'}
                  {tab === 'pending' && 'Entries waiting to be synced'}
                  {tab === 'synced' && 'Successfully synced to server'}
                  {tab === 'error' && 'Entries that failed to sync'}
                </CardDescription>
              </CardHeader>
              <CardContent>
                {entries.filter(e => tab === 'all' || e.status === tab).length === 0 ? (
                  <div className="text-center py-8 text-muted-foreground">
                    <Leaf className="h-12 w-12 mx-auto mb-2 opacity-50" />
                    <p>No entries in this category</p>
                  </div>
                ) : (
                  <div className="space-y-3">
                    {entries
                      .filter(e => tab === 'all' || e.status === tab)
                      .map(entry => (
                        <div key={entry.id} className="p-4 border rounded-lg">
                          <div className="flex items-start justify-between">
                            <div>
                              <div className="flex items-center gap-2 mb-1">
                                <span className="font-mono text-sm">{entry.accessionNumber}</span>
                                {getStatusBadge(entry.status)}
                              </div>
                              <p className="font-medium italic">
                                {entry.genus} {entry.species}
                                {entry.commonName && <span className="not-italic text-muted-foreground"> ({entry.commonName})</span>}
                              </p>
                              <div className="text-sm text-muted-foreground mt-1">
                                <span>Origin: {entry.origin}</span>
                              </div>
                              <div className="text-sm text-muted-foreground mt-1">
                                <span>Collected: {entry.collectionDate}</span>
                                {entry.latitude != null && entry.longitude != null && (
                                  <span className="ml-3">
                                    <MapPin className="h-3 w-3 inline mr-1" />
                                    {entry.latitude.toFixed(4)}, {entry.longitude.toFixed(4)}
                                  </span>
                                )}
                              </div>
                              {entry.accessionId && <Link className="underline" to={'/seed-bank/accessions/' + entry.accessionId}>View saved collection</Link>}
                              {entry.errorMessage && (
                                <p className="text-sm text-red-600 mt-1">{entry.errorMessage}</p>
                              )}
                            </div>
                            <div className="flex gap-2">
                              {(entry.status === 'draft' || entry.status === 'error') && (
                                <Button size="sm" variant="outline" disabled={syncing} onClick={() => markForSync(entry.id)}>
                                  <Upload className="h-4 w-4 mr-1" />
                                  Mark for Sync
                                </Button>
                              )}
                              {entry.status !== 'synced' && (
                                <Button size="sm" variant="ghost" disabled={syncing} onClick={() => handleDeleteEntry(entry.id)}>
                                  <Trash2 className="h-4 w-4" />
                                </Button>
                              )}
                            </div>
                          </div>
                        </div>
                      ))}
                  </div>
                )}
              </CardContent>
            </Card>
          </TabsContent>
        ))}
      </Tabs>
    </div>
  );
}

export default OfflineDataEntry;
