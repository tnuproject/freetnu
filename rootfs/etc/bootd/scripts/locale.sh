# The C library reads the rules of a language (dates, numbers, sorting) from
# /usr/lib/locale: they are made once from /usr/share/i18n. The language of the
# system comes first, then those of the installer, so that a user can choose
# another in the settings of the desktop.
test -x /usr/bin/localedef || exit 0
D=/usr/lib/locale
mkdir -p $D
make() {
    [ -d $D/$1.utf8 ] && return
    [ -e /usr/share/i18n/locales/$1 ] || return
    nice -n 19 localedef -c -i $1 -f UTF-8 $D/$1.utf8.new 2>/dev/null
    mv $D/$1.utf8.new $D/$1.utf8
}
if [ -r /etc/locale.conf ]; then . /etc/locale.conf; fi
make $(echo ${LANG:-en_US} | cut -d. -f1)
make en_US
# (only where there is a desktop whose settings offer them)
test -d /usr/share/wayland-sessions || exit 0
for l in it_IT de_DE fr_FR es_ES pt_BR pt_PT en_GB nl_NL pl_PL ru_RU uk_UA cs_CZ sv_SE da_DK nb_NO fi_FI hu_HU ro_RO tr_TR el_GR ja_JP ko_KR zh_CN zh_TW ar_EG he_IL hi_IN; do make $l; done
