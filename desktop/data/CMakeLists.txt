set(id io.github.hofheinz.prmp.photos)

install(FILES ${id}.desktop DESTINATION ${KDE_INSTALL_APPDIR})
install(FILES ${id}.metainfo.xml DESTINATION ${KDE_INSTALL_METAINFODIR})
# In Plasma's popup for a memory card or drive that was plugged in.
install(FILES prmp-photos-copy.desktop DESTINATION ${KDE_INSTALL_DATADIR}/solid/actions)
# In the file manager's menu for a folder.
install(PROGRAMS prmp-photos-folder.desktop DESTINATION ${KDE_INSTALL_DATADIR}/kio/servicemenus)
# What the firewall has to let in for photos from phones (src/firewall.cpp).
install(FILES prmp-photos.ufw DESTINATION ${KDE_INSTALL_FULL_SYSCONFDIR}/ufw/applications.d RENAME prmp-photos)
install(FILES prmp-photos-firewalld.xml DESTINATION lib/firewalld/services RENAME prmp-photos.xml)
ecm_install_icons(ICONS sc-apps-${id}.svg DESTINATION ${KDE_INSTALL_ICONDIR})
# The service (player/prmp-photosd, built with cargo) in the user's session.
configure_file(prmp-photosd.service.in prmp-photosd.service @ONLY)
install(FILES ${CMAKE_CURRENT_BINARY_DIR}/prmp-photosd.service DESTINATION ${KDE_INSTALL_SYSTEMDUSERUNITDIR})
