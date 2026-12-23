Add-Type -AssemblyName System.Drawing
$o=$args[0]; New-Item -ItemType Directory -Force $o | Out-Null
$b=New-Object Drawing.Bitmap 1600,1200; $g=[Drawing.Graphics]::FromImage($b); $g.SmoothingMode='AntiAlias'; $g.TextRenderingHint='AntiAliasGridFit'; $g.Clear([Drawing.Color]::White)
$f=New-Object Drawing.Font 'Arial',44; $y=70
foreach($l in 'BETTER MARKET','Ekmek 12,50','Peynir 184,90','KDV 19,74','TOPLAM 197,40','Tel: 0532 123 45 67','www.ornek.com.tr','bilgi@ornek.com.tr'){ $g.DrawString($l,$f,[Drawing.Brushes]::Black,120,$y); $y+=125 }
$b.Save("$o\fis.png",'Png'); $g.Dispose()
$b=New-Object Drawing.Bitmap 1600,1200; $g=[Drawing.Graphics]::FromImage($b); $g.SmoothingMode='AntiAlias'
$g.FillRectangle((New-Object Drawing.Drawing2D.LinearGradientBrush (New-Object Drawing.Rectangle 0,0,1600,1200),([Drawing.Color]::FromArgb(150,190,220)),([Drawing.Color]::FromArgb(90,130,80)),90),0,0,1600,1200)
$p=New-Object Drawing.Drawing2D.GraphicsPath; $p.AddEllipse(560,360,480,480); $r=New-Object Drawing.Drawing2D.PathGradientBrush $p; $r.CenterPoint=New-Object Drawing.PointF 720,500; $r.CenterColor=[Drawing.Color]::FromArgb(255,170,120); $r.SurroundColors=@([Drawing.Color]::FromArgb(190,30,20)); $g.FillPath($r,$p)
$q=New-Object Drawing.Imaging.EncoderParameters 1; $q.Param[0]=New-Object Drawing.Imaging.EncoderParameter ([Drawing.Imaging.Encoder]::Quality),92L
$b.Save("$o\top.jpg",([Drawing.Imaging.ImageCodecInfo]::GetImageEncoders()|?{$_.MimeType -eq 'image/jpeg'}),$q)
