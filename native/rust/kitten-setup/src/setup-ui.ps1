$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Windows.Forms,System.Drawing
[Windows.Forms.Application]::EnableVisualStyles()
[Console]::OutputEncoding = [Text.UTF8Encoding]::new($false)

$fr = [Globalization.CultureInfo]::CurrentUICulture.TwoLetterISOLanguageName -eq 'fr'
function Text($french, $english) { if ($fr) { $french } else { $english } }
function Color($hex) { [Drawing.ColorTranslator]::FromHtml($hex) }

$background = Color '#0b0c1a'
$surface = Color '#19192b'
$border = Color '#39354f'
$muted = Color '#bdb8d0'
$accent = Color '#c6b0ff'
$errorColor = Color '#ffb8cb'
$status = $env:OPEN_KITTEN_SETUP_STATUS
$upgrade = $env:OPEN_KITTEN_SETUP_UPGRADE -eq '1'

$form = [Windows.Forms.Form]::new()
$form.Text = Text "Installation d’Open Kitten" 'Open Kitten Setup'
$form.StartPosition = 'CenterScreen'
$form.FormBorderStyle = 'FixedDialog'
$form.MaximizeBox = $false
$form.MinimizeBox = $false
$form.BackColor = $background
$form.ForeColor = Color '#fbfaff'
$form.Font = [Drawing.Font]::new('Segoe UI', 10)
$form.AutoScaleDimensions = [Drawing.SizeF]::new(96, 96)
$form.AutoScaleMode = 'Dpi'
$form.ClientSize = [Drawing.Size]::new(620, 374)
$form.SuspendLayout()

function Place($control, $x, $y, $width, $height) {
    $control.SetBounds($x, $y, $width, $height)
    $form.Controls.Add($control)
}

function Label($caption, $x, $y, $width, $height, $color) {
    $control = [Windows.Forms.Label]::new()
    $control.Text = $caption
    $control.ForeColor = $color
    Place $control $x $y $width $height
    $control
}

function Button($label, $x, $y, $width, [switch]$Primary) {
    $control = [Windows.Forms.Button]::new()
    $control.Text = $label
    $control.FlatStyle = 'Flat'
    $control.FlatAppearance.BorderColor = $border
    $control.BackColor = $surface
    if ($Primary) {
        $control.BackColor = $accent
        $control.ForeColor = $background
        $control.FlatAppearance.BorderColor = $accent
        $control.FlatAppearance.MouseOverBackColor = Color '#d9c9ff'
    }
    Place $control $x $y $width 36
    $control
}

$windowIcon = $null
try {
    if ($env:OPEN_KITTEN_SETUP_ICON_SOURCE) {
        try {
            $windowIcon = [Drawing.Icon]::ExtractAssociatedIcon($env:OPEN_KITTEN_SETUP_ICON_SOURCE)
        } catch {
            # Icon extraction may be unavailable, for example on a UNC path.
            $form.ShowIcon = $false
        }
        if ($windowIcon) { $form.Icon = $windowIcon }
    }
    $strip = [Windows.Forms.Panel]::new()
    $strip.BackColor = $accent
    Place $strip 0 0 620 3

    $title = Label 'Open Kitten' 26 19 420 47 $form.ForeColor
    $title.Font = [Drawing.Font]::new('Segoe UI', 26, [Drawing.FontStyle]::Bold)
    $version = Label $env:OPEN_KITTEN_SETUP_VERSION 474 33 118 26 $accent
    $version.TextAlign = 'MiddleRight'

    if ($status) {
        $headline = switch ($status) {
            'success'      { Text 'Installation terminée' 'Installation complete' }
            'launch-error' { Text 'Open Kitten est installé' 'Open Kitten is installed' }
            default        { Text "Échec de l’installation" 'Installation failed' }
        }
        $heading = Label $headline 28 88 564 31 $form.ForeColor
        $heading.Font = [Drawing.Font]::new('Segoe UI', 14, [Drawing.FontStyle]::Bold)
        $summary = switch ($status) {
            'success'      { Text 'Open Kitten est prêt à être utilisé.' 'Open Kitten is ready to use.' }
            'launch-error' { Text "Le navigateur n’a pas pu démarrer. Tu peux le relancer depuis le menu Démarrer." 'The browser could not start. You can try opening it from the Start Menu.' }
            default        { Text "Consulte les détails ci-dessous avant de relancer l’assistant." 'Review the details below before running the installer again.' }
        }
        [void](Label $summary 28 127 564 46 $muted)
        $details = [Windows.Forms.TextBox]::new()
        $details.ReadOnly = $true
        $details.Multiline = $true
        $details.ScrollBars = 'Vertical'
        $details.BackColor = $surface
        $details.ForeColor = $form.ForeColor
        $details.AccessibleName = Text "Détails de l’installation" 'Installation details'
        $details.Text = $env:OPEN_KITTEN_SETUP_MESSAGE
        Place $details 28 181 564 110
        $finish = Button (Text 'Fermer' 'Close') 440 312 152 -Primary
        $finish.DialogResult = 'OK'
        $form.AcceptButton = $finish
        $form.CancelButton = $finish
        $form.ActiveControl = $finish
        $form.ResumeLayout()
        [void]$form.ShowDialog()
        exit 0
    }

    $headingText = if ($upgrade) { Text 'Mettre à jour le navigateur' 'Update the browser' } else { Text 'Installer le navigateur' 'Install the browser' }
    $heading = Label $headingText 28 83 564 31 $form.ForeColor
    $heading.Font = [Drawing.Font]::new('Segoe UI', 14, [Drawing.FontStyle]::Bold)
    $info = if ($upgrade) {
        Text 'Tes profils et réglages seront conservés. Ferme Open Kitten avant de continuer.' 'Your profiles and settings will be kept. Close Open Kitten before continuing.'
    } else {
        Text 'Installation pour ton compte Windows. Microsoft Edge WebView2 Evergreen est requis pour afficher les sites.' 'Installs for your Windows account. Microsoft Edge WebView2 Evergreen is required to display websites.'
    }
    [void](Label $info 28 121 564 48 $muted)

    $label = Label (Text "Dossier d’installation" 'Installation folder') 28 175 564 22 $form.ForeColor
    $path = [Windows.Forms.TextBox]::new()
    $path.Text = $env:OPEN_KITTEN_SETUP_DIR
    $path.AccessibleName = $label.Text
    $path.BackColor = $surface
    $path.ForeColor = $form.ForeColor
    $path.ReadOnly = $upgrade
    if ($upgrade) {
        Place $path 28 205 564 29
    } else {
        Place $path 28 205 442 29
        $browse = Button (Text 'Parcourir…' 'Browse…') 480 199 112
        $browse.Add_Click({
            $dialog = [Windows.Forms.FolderBrowserDialog]::new()
            try {
                if ([IO.Directory]::Exists($path.Text)) { $dialog.SelectedPath = $path.Text }
                if ($dialog.ShowDialog($form) -eq 'OK') { $path.Text = $dialog.SelectedPath }
            } finally { $dialog.Dispose() }
        })
    }

    $validation = Label '' 28 240 564 23 $errorColor
    $validation.AccessibleName = Text 'Erreur de dossier' 'Folder error'
    $path.Add_TextChanged({ $validation.Text = '' })

    $launch = [Windows.Forms.CheckBox]::new()
    $launch.Text = Text 'Ouvrir Open Kitten à la fin' 'Open Open Kitten when finished'
    $launch.Checked = $true
    Place $launch 28 269 564 27

    $cancel = Button (Text 'Annuler' 'Cancel') 319 312 109
    $cancel.DialogResult = 'Cancel'
    $form.CancelButton = $cancel
    $action = if ($upgrade) { Text 'Mettre à jour' 'Update' } else { Text 'Installer' 'Install' }
    $install = Button $action 440 312 152 -Primary
    $form.AcceptButton = $install
    $install.Add_Click({
        $target = $path.Text.Trim()
        try {
            if ($target -notmatch '^(?:[A-Za-z]:[\\/]|[\\/]{2}[^\\/]+[\\/][^\\/]+)') {
                throw 'Expected an absolute drive or UNC path.'
            }
            $target = [IO.Path]::GetFullPath($target)
            if ([IO.File]::Exists($target)) { throw 'The target is a file.' }
        } catch {
            $validation.Text = Text 'Choisis un dossier avec un chemin Windows complet et valide.' 'Choose a folder with a valid, absolute Windows path.'
            [void]$path.Focus()
            return
        }
        $path.Text = $target
        $form.DialogResult = 'OK'
    })

    $form.ActiveControl = $path
    $form.ResumeLayout()
    if ($form.ShowDialog() -ne 'OK') { exit 2 }
    if ($launch.Checked) { 'launch' } else { 'close' }
    $path.Text
} finally {
    $form.Dispose()
    if ($windowIcon) { $windowIcon.Dispose() }
}
