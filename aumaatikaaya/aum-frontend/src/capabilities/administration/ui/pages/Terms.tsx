/** Compact UI summary of the repository's controlling license files. */

import { Link } from 'react-router-dom'

import { Button } from '@/components/ui/button'
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from '@/components/ui/card'

export function Terms() {
  return (
    <div className="space-y-6 animate-fade-in max-w-4xl mx-auto">
      <div className="flex flex-col sm:flex-row sm:items-center justify-between gap-4">
        <div>
          <h1 className="text-2xl lg:text-3xl font-bold">License & Terms</h1>
          <p className="text-muted-foreground mt-1">
            Source-available license with research, education, evaluation, and commercial terms
          </p>
        </div>
        <Link to="/privacy">
          <Button variant="outline">Privacy Policy</Button>
        </Link>
      </div>

      <Card className="border-amber-200 bg-amber-50/60">
        <CardHeader>
          <CardTitle>Read the controlling files</CardTitle>
          <CardDescription>
            This screen is a plain-language orientation, not a substitute for the repository terms.
          </CardDescription>
        </CardHeader>
        <CardContent className="space-y-2 text-sm">
          <p><code>LICENSE</code> — BijMantra Source-Available License and Terms 2.0</p>
          <p>Research, education, evaluation, fee, and sponsorship schedules are included in <code>LICENSE</code>.</p>
          <p><code>TRADEMARK_POLICY.md</code> — branding and naming terms</p>
        </CardContent>
      </Card>

      <div className="grid gap-4 md:grid-cols-3">
        <Card>
          <CardHeader>
            <CardTitle className="text-lg">Source available</CardTitle>
          </CardHeader>
          <CardContent className="text-sm text-muted-foreground">
            Source visibility permits limited source review; it does not grant permission to run,
            deploy, or otherwise use BijMantra.
          </CardContent>
        </Card>

        <Card>
          <CardHeader>
            <CardTitle className="text-lg">Signed agreement required</CardTitle>
          </CardHeader>
          <CardContent className="text-sm text-muted-foreground">
            Research, education, evaluation, pilot, and other use beyond limited source review
            requires a written license agreement signed by both parties before use begins.
          </CardContent>
        </Card>

        <Card>
          <CardHeader>
            <CardTitle className="text-lg">Zero-fee is not automatic</CardTitle>
          </CardHeader>
          <CardContent className="text-sm text-muted-foreground">
            Every use beyond limited source review requires a signed written license agreement.
            A zero-fee tier, sponsorship, or non-commercial purpose does not waive this requirement.
          </CardContent>
        </Card>
      </div>

      <Card>
        <CardHeader>
          <CardTitle>Questions or licensing requests</CardTitle>
        </CardHeader>
        <CardContent>
          <a href="mailto:hello@bijmantra.org?subject=BijMantra License Inquiry">
            <Button>Contact hello@bijmantra.org</Button>
          </a>
        </CardContent>
      </Card>
    </div>
  )
}
