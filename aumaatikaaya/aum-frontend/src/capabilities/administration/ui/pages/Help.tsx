/**
 * Help & Documentation Page
 * User guide and BrAPI reference
 */

import { Link } from 'react-router-dom'
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from '@/components/ui/card'
import { Badge } from '@/components/ui/badge'
import { Tabs, TabsContent, TabsList, TabsTrigger } from '@/components/ui/tabs'
import { SmartIcon } from '@/shared/lib/icons'

export function Help() {
  const modules = [
    { name: 'Programs', icon: '🌾', path: '/programs', desc: 'Manage breeding programs and objectives' },
    { name: 'Germplasm', icon: '🌱', path: '/germplasm', desc: 'Track genetic material with MCPD-aligned passport data' },
    { name: 'Research Seed Lots', icon: 'package', path: '/seed-bank/lots', desc: 'Research lot registration and stock movements in Seed Bank' },
    { name: 'Crosses', icon: '🧬', path: '/crosses', desc: 'Plan and record breeding crosses' },
    { name: 'Traits', icon: '🔬', path: '/traits', desc: 'Define observation variables (trait + method + scale)' },
    { name: 'Observations', icon: '📋', path: '/observations', desc: 'Collect and manage phenotypic data' },
    { name: 'Units', icon: '🌿', path: '/observationunits', desc: 'Manage plots, plants, and samples' },
    { name: 'Events', icon: '📆', path: '/events', desc: 'Log field activities and treatments' },
    { name: 'Trials', icon: '🧪', path: '/trials', desc: 'Organize field trials' },
    { name: 'Studies', icon: '📈', path: '/studies', desc: 'Research studies within trials' },
    { name: 'Locations', icon: '📍', path: '/locations', desc: 'Field sites with coordinates' },
    { name: 'Samples', icon: '🧫', path: '/samples', desc: 'Genotyping sample management' },
    { name: 'People', icon: '👥', path: '/people', desc: 'Team members and contacts' },
    { name: 'Lists', icon: '📋', path: '/lists', desc: 'Organize items into lists' },
    { name: 'Seasons', icon: 'calendarDays', path: '/seasons', desc: 'Growing seasons and time periods' },
  ]

  return (
    <div className="max-w-4xl mx-auto space-y-6 animate-fade-in">
      <div>
        <h1 className="text-2xl lg:text-3xl font-bold">Help & Documentation</h1>
        <p className="text-muted-foreground mt-1">Learn how to use Bijmantra</p>
      </div>

      <Tabs defaultValue="quickstart" className="w-full">
        <TabsList className="grid w-full grid-cols-2 md:grid-cols-4">
          <TabsTrigger value="quickstart">Quick Start</TabsTrigger>
          <TabsTrigger value="modules">Modules</TabsTrigger>
          <TabsTrigger value="brapi">BrAPI</TabsTrigger>
          <TabsTrigger value="about">About</TabsTrigger>
        </TabsList>

        <TabsContent value="quickstart" className="space-y-6 mt-6">
          <Card>
            <CardHeader>
              <CardTitle>Getting Started</CardTitle>
              <CardDescription>Start using Bijmantra in 5 steps</CardDescription>
            </CardHeader>
            <CardContent className="space-y-4">
              <div className="flex gap-4 p-4 bg-muted rounded-lg">
                <div className="w-8 h-8 rounded-full bg-primary text-white flex items-center justify-center font-bold">1</div>
                <div>
                  <h4 className="font-semibold">Create a Program</h4>
                  <p className="text-sm text-muted-foreground">Start by creating a breeding program to organize your work</p>
                  <Link to="/programs/new" className="text-primary text-sm hover:underline">Create Program →</Link>
                </div>
              </div>
              <div className="flex gap-4 p-4 bg-muted rounded-lg">
                <div className="w-8 h-8 rounded-full bg-primary text-white flex items-center justify-center font-bold">2</div>
                <div>
                  <h4 className="font-semibold">Add Germplasm</h4>
                  <p className="text-sm text-muted-foreground">Register your genetic material with MCPD-aligned passport data</p>
                  <Link to="/germplasm/new" className="text-primary text-sm hover:underline">Add Germplasm →</Link>
                </div>
              </div>
              <div className="flex gap-4 p-4 bg-muted rounded-lg">
                <div className="w-8 h-8 rounded-full bg-primary text-white flex items-center justify-center font-bold">3</div>
                <div>
                  <h4 className="font-semibold">Define Traits</h4>
                  <p className="text-sm text-muted-foreground">Create observation variables with trait, method, and scale</p>
                  <Link to="/traits/new" className="text-primary text-sm hover:underline">Define Trait →</Link>
                </div>
              </div>
              <div className="flex gap-4 p-4 bg-muted rounded-lg">
                <div className="w-8 h-8 rounded-full bg-primary text-white flex items-center justify-center font-bold">4</div>
                <div>
                  <h4 className="font-semibold">Create a Trial & Study</h4>
                  <p className="text-sm text-muted-foreground">Set up field trials and studies for data collection</p>
                  <Link to="/trials/new" className="text-primary text-sm hover:underline">Create Trial →</Link>
                </div>
              </div>
              <div className="flex gap-4 p-4 bg-muted rounded-lg">
                <div className="w-8 h-8 rounded-full bg-primary text-white flex items-center justify-center font-bold">5</div>
                <div>
                  <h4 className="font-semibold">Collect Data</h4>
                  <p className="text-sm text-muted-foreground">Record observations using the mobile-friendly data collection interface</p>
                  <Link to="/observations/collect" className="text-primary text-sm hover:underline">Collect Data →</Link>
                </div>
              </div>
            </CardContent>
          </Card>
        </TabsContent>

        <TabsContent value="modules" className="space-y-6 mt-6">
          <div className="grid grid-cols-1 sm:grid-cols-2 lg:grid-cols-3 gap-4">
            {modules.map((module) => (
              <Link key={module.path} to={module.path}>
                <Card className="h-full hover:shadow-md transition-shadow cursor-pointer">
                  <CardContent className="p-4">
                    <div className="flex items-center gap-3 mb-2">
                      <SmartIcon icon={module.icon} size="xl" className="text-muted-foreground" />
                      <h3 className="font-semibold">{module.name}</h3>
                    </div>
                    <p className="text-sm text-muted-foreground">{module.desc}</p>
                  </CardContent>
                </Card>
              </Link>
            ))}
          </div>
        </TabsContent>

        <TabsContent value="brapi" className="space-y-6 mt-6">
          <Card>
            <CardHeader>
              <CardTitle>BrAPI v2.1 Interoperability</CardTitle>
              <CardDescription>Interoperability target for relevant breeding workflows</CardDescription>
            </CardHeader>
            <CardContent className="space-y-4">
              <p>
                BrAPI v2.1 remains an interoperability standard for applicable plant-breeding
                capabilities. Support is capability-specific and must be verified against the
                active API contract; this prototype does not claim blanket operation coverage.
              </p>

              <div className="p-4 bg-muted rounded-lg">
                <h4 className="font-semibold mb-2">Resources</h4>
                <ul className="space-y-1 text-sm">
                  <li><a href="https://brapi.org" target="_blank" rel="noopener noreferrer" className="text-primary hover:underline">BrAPI Official Website</a></li>
                  <li><a href="https://app.swaggerhub.com/apis/PlantBreedingAPI/" target="_blank" rel="noopener noreferrer" className="text-primary hover:underline">BrAPI Specification (SwaggerHub)</a></li>
                  <li><a href="https://github.com/plantbreeding/BrAPI" target="_blank" rel="noopener noreferrer" className="text-primary hover:underline">BrAPI GitHub Repository</a></li>
                </ul>
              </div>
            </CardContent>
          </Card>
        </TabsContent>

        <TabsContent value="about" className="space-y-6 mt-6">
          <Card>
            <CardHeader>
              <CardTitle>About Bijmantra</CardTitle>
              <CardDescription>Pre-production agricultural platform prototype</CardDescription>
            </CardHeader>
            <CardContent className="space-y-4">
              <p>
                Bijmantra is a pre-production prototype used to define and validate agricultural
                workflows, contracts, and a future Rust-based Cell Architecture. Individual
                screens and integrations vary in readiness and are not production claims.
              </p>
              
              <div className="grid grid-cols-1 sm:grid-cols-2 gap-4">
                <div className="p-4 bg-muted rounded-lg text-center">
                  <h4 className="font-semibold text-sm">Lifecycle</h4>
                  <p className="text-2xl font-mono text-primary">Prototype</p>
                </div>
                <div className="p-4 bg-muted rounded-lg text-center">
                  <h4 className="font-semibold text-sm">Architecture Direction</h4>
                  <p className="text-lg font-mono text-primary">Rust Cells</p>
                </div>
              </div>

              <div className="p-4 bg-muted rounded-lg">
                <h4 className="font-semibold mb-2">License</h4>
                <p className="text-sm text-muted-foreground">
                  Bijmantra is source-available under the repository's commercial license and
                  research, education, and evaluation addendum; it is not permissively licensed.
                </p>
              </div>

              <div className="flex gap-2">
                <Link to="/about">
                  <Badge variant="outline" className="cursor-pointer hover:bg-muted">ℹ️ Full About Page</Badge>
                </Link>
              </div>
            </CardContent>
          </Card>
        </TabsContent>
      </Tabs>
    </div>
  )
}
