Name:           proton-doctor
Version:        1.0.1
Release:        1%{?dist}
Summary:        Find out why a Steam or Proton game won't run
License:        GPL-3.0-or-later AND OFL-1.1
Source0:        %{name}-%{version}.tar.gz

BuildRequires:  cargo
BuildRequires:  rust
BuildRequires:  gcc
BuildRequires:  pkgconfig(webkit2gtk-4.1)
BuildRequires:  pkgconfig(gtk+-3.0)
BuildRequires:  pkgconfig(libsoup-3.0)
BuildRequires:  pkgconfig(javascriptcoregtk-4.1)
BuildRequires:  desktop-file-utils
Requires:       webkit2gtk4.1
Recommends:     mangohud
Recommends:     glx-utils

%global debug_package %{nil}

%description
Reads your drivers, Vulkan setup, Steam libraries and Proton logs, explains
what is wrong with evidence, and offers reversible fixes. Runs without root
and never uploads anything.

%prep
%autosetup

%build
cargo build --release --locked

%install
DESTDIR=%{buildroot} PREFIX=%{_prefix} sh packaging/install.sh
desktop-file-validate %{buildroot}%{_datadir}/applications/io.github.protondoctor.desktop

%files
%license LICENSE
%{_bindir}/proton-doctor
%{_datadir}/applications/io.github.protondoctor.desktop
%{_datadir}/icons/hicolor/128x128/apps/io.github.protondoctor.png
%{_docdir}/proton-doctor/README.md
