package io.github.hofheinz.prmp

import io.github.hofheinz.prmp.api.ApiClient
import io.github.hofheinz.prmp.api.ApiJson
import io.github.hofheinz.prmp.api.Photo
import io.github.hofheinz.prmp.api.PhotoAlbumDetail
import io.github.hofheinz.prmp.api.PhotoAlbumList
import io.github.hofheinz.prmp.api.PhotoFolder
import io.github.hofheinz.prmp.api.PhotoLibrary
import io.github.hofheinz.prmp.api.PhotoLibraryList
import io.github.hofheinz.prmp.api.PhotosInfo
import io.github.hofheinz.prmp.api.PlayerStatus
import io.github.hofheinz.prmp.data.PhonePhoto
import io.github.hofheinz.prmp.data.PhotoAccess
import io.github.hofheinz.prmp.data.ServerConfig
import io.github.hofheinz.prmp.data.Token
import io.github.hofheinz.prmp.data.UploadMark
import io.github.hofheinz.prmp.data.UploadSettings
import io.github.hofheinz.prmp.data.batches
import io.github.hofheinz.prmp.data.isCameraFolder
import io.github.hofheinz.prmp.data.phoneFolders
import io.github.hofheinz.prmp.data.photosToUpload
import io.github.hofheinz.prmp.data.takenText
import io.github.hofheinz.prmp.ui.photos.byLibrary
import io.github.hofheinz.prmp.ui.photos.ours
import io.github.hofheinz.prmp.ui.photos.takenAt
import java.time.LocalDateTime
import java.time.ZoneId
import okhttp3.HttpUrl
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

/** Photos: what the player says of them (docs/API.md), and which ones of this device go to it. */
class PhotosTest {
    @Test
    fun albumsAreShownByWhoseTheyAre() {
        val all = ApiJson.decodeFromString(
            PhotoAlbumList.serializer(),
            """{"albums": [{"id": "Holiday", "library": null, "title": "Holiday"}, {"id": "ben:Kassel", "library": "ben", "title": "Kassel"},
                {"id": "Anna:Berlin", "library": "Anna", "title": "Berlin"}, {"id": "Winter", "title": "Winter"}, {"id": "Anna:Frankfurt", "library": "Anna", "title": "Frankfurt"}]}""",
        ).albums
        assertEquals(
            listOf(null to listOf("Holiday", "Winter"), "Anna" to listOf("Berlin", "Frankfurt"), "ben" to listOf("Kassel")),
            byLibrary(all).map { (library, albums) -> library to albums.map { it.title } },
        )
        assertEquals(listOf("Holiday", "Winter"), all.filter { it.ours }.map { it.id })
        assertTrue(byLibrary(emptyList()).isEmpty())
    }

    @Test
    fun readsTheLibraries() {
        val all = ApiJson.decodeFromString(
            PhotoLibraryList.serializer(),
            """{"libraries": [{"name": "anna", "device": "laptop", "complete": 1782000000, "folder": "Libraries/anna", "photos": 1234, "albums": 5},
                {"name": "ben", "device": "desk", "complete": 0, "folder": "Libraries/ben", "photos": 0, "albums": 0}], "free": 5000000000}""",
        ).libraries
        assertEquals(listOf(PhotoLibrary("anna", "laptop", 1782000000, 1234, 5), PhotoLibrary("ben", "desk")), all)
    }

    @Test
    fun readsAnAlbum() {
        val d = ApiJson.decodeFromString(
            PhotoAlbumDetail.serializer(),
            """{"album": {"id": "Sommer & Meer", "title": "Sommer & Meer", "version": 4503599627370497, "modified": 1782000000, "photos": 3, "missing": 1,
                "changed": 1, "folder": "2026/Kassel", "new": 1, "cover": {"file": "2026/Kassel/a.jpg", "width": 4000, "height": 3000, "taken": null, "version": "a1"}},
                "photos": [
                {"index": 0, "file": "2026/Kassel/a.jpg", "width": 4000, "height": 3000, "taken": "2026-07-12T12:39:10", "version": "a1", "rotate": 90,
                 "crop": [0.1, 0, 1, 0.5], "caption": "Am Wasser", "state": "ok"},
                {"index": 1, "file": "2026/b.heic", "width": 100, "height": 50, "taken": null, "version": "b2", "rotate": 0, "crop": null, "caption": "", "state": "changed"},
                {"index": 2, "file": "c.jpg", "width": null, "height": null, "taken": null, "version": null, "rotate": 180, "crop": null, "caption": "", "state": "missing"}],
                "new": [{"file": "2026/Kassel/d.jpg", "width": 1, "height": 1, "taken": null, "version": "d"}]}""",
        )
        assertEquals(4503599627370497, d.album.version)
        assertEquals("2026/Kassel", d.album.folder)
        assertEquals(1, d.new.size)
        val (a, b, c) = d.photos
        assertEquals(listOf(0.1f, 0f, 1f, 0.5f), a.crop)
        assertEquals(90, a.rotate)
        assertEquals("a.jpg" to "2026/Kassel", a.name to a.folder)
        assertEquals(LocalDateTime.of(2026, 7, 12, 12, 39, 10), takenAt(a.taken))
        assertFalse(a.changed || a.missing)
        assertTrue(b.changed)
        assertTrue(c.missing)
        assertEquals("", c.folder)
        assertNull(takenAt("yesterday"))
    }

    @Test
    fun readsTheLibrary() {
        val i = ApiJson.decodeFromString(
            PhotosInfo.serializer(),
            """{"settings": {"seconds": 12, "fade": false, "captions": true, "shuffle": true, "order": "name"}, "photos": 1200, "loose": 80,
                "unreadable": [{"file": "x.jpg", "why": "no picture"}], "unreadable_albums": [{"id": "y", "why": "line 3"}],
                "scan": {"scanning": false, "last": {"at": 1782000000, "seen": 1200}}}""",
        )
        assertEquals(12, i.settings.seconds)
        assertEquals("name", i.settings.order)
        assertEquals("x.jpg", i.unreadable.single().file)
        assertEquals("y", i.unreadableAlbums.single().id)
        val f = ApiJson.decodeFromString(
            PhotoFolder.serializer(),
            """{"folder": "2026", "folders": [{"folder": "2026/Kassel", "name": "Kassel", "photos": 30, "cover": null}], "photos": []}""",
        )
        assertEquals("Kassel", f.folders.single().name)
    }

    @Test
    fun knowsTheSlideshow() {
        val s = ApiJson.decodeFromString(
            PlayerStatus.serializer(),
            """{"type": "status", "seq": 1, "state": "stopped", "overlay": {"kind": "photos", "title": "Kassel", "album": null, "folder": "2026/Kassel",
                "index": 11, "count": 48, "paused": true, "shuffle": false, "photo": {"file": "2026/Kassel/a.jpg", "width": 1, "height": 1, "taken": null, "version": "v"}}}""",
        )
        val show = s.slideshow
        assertNotNull(show)
        assertEquals(listOf(11, 48), listOf(show!!.index, show.count))
        assertTrue(show.paused)
        assertEquals("2026/Kassel/a.jpg", show.photo?.file)
        assertNull(s.infoPage)
        assertNull(s.teletext)
    }

    @Test
    fun asksForAPictureAsTheAlbumShowsIt() {
        val api = ApiClient(ServerConfig("192.0.2.1", 7710, "00", Token("t"), deviceId = 1, role = "admin", id = 1))
        val photo = Photo("Straße/a & b.jpg", version = "v1", rotate = 90, crop = listOf(0f, 0.25f, 1f, 0.75f))
        val u = HttpUrl.Builder().scheme("https").host("x").build().resolve(api.photoUrl(photo, 240))!!
        assertEquals("Straße/a & b.jpg", u.queryParameter("file"))
        assertEquals(listOf("240", "90", "0.0,0.25,1.0,0.75", "v1"), listOf("size", "rotate", "crop", "version").map(u::queryParameter))
        // The photo as it is.
        val plain = HttpUrl.Builder().scheme("https").host("x").build().resolve(api.photoUrl(photo, 1080, rotate = 0, crop = null))!!
        assertNull(plain.queryParameter("rotate"))
        assertNull(plain.queryParameter("crop"))
    }

    private fun photo(id: Long, added: Long = 100 + id, path: String = "DCIM/Camera/", size: Long = 1000) = PhonePhoto(id, "$id.jpg", path, added, added, size)

    @Test
    fun uploadsWhatIsNewInTheFolders() {
        val all = listOf(photo(1), photo(2), photo(3, path = "Pictures/Screenshots/"), photo(4), photo(5, path = "DCIM/Screenshots/"), photo(6, size = 400L * 1024 * 1024))
        val on = UploadSettings(on = true, since = 0)
        // The camera's, latest first; not what is too large for the player.
        assertEquals(listOf(4L, 2L, 1L), photosToUpload(all, on, emptyMap()).map { it.id })
        assertEquals(listOf(4L), photosToUpload(all, on.copy(since = 103), emptyMap()).map { it.id })
        assertEquals(listOf(3L), photosToUpload(all, on.copy(folders = setOf("Pictures/Screenshots/")), emptyMap()).map { it.id })
        assertEquals(emptyList<Long>(), photosToUpload(all, on.copy(folders = emptySet()), emptyMap()).map { it.id })
        // What is there already is left out, unless it changed since.
        val done = mapOf(4L to UploadMark(104, 1000), 2L to UploadMark(90, 1000))
        assertEquals(listOf(2L, 1L), photosToUpload(all, on, done).map { it.id })
    }

    @Test
    fun asksForWhatEachAndroidKnows() {
        fun asked(sdk: Int) = PhotoAccess.permissions(sdk).map { it.substringAfterLast('.') }
        assertEquals(listOf("READ_EXTERNAL_STORAGE", "ACCESS_MEDIA_LOCATION"), asked(29))
        assertEquals(listOf("READ_EXTERNAL_STORAGE", "ACCESS_MEDIA_LOCATION"), asked(32))
        assertEquals(listOf("READ_MEDIA_IMAGES", "ACCESS_MEDIA_LOCATION"), asked(33))
        assertEquals(listOf("READ_MEDIA_IMAGES", "READ_MEDIA_VISUAL_USER_SELECTED", "ACCESS_MEDIA_LOCATION"), asked(34))
        assertEquals(asked(34), asked(37))
    }

    @Test
    fun knowsTheCamerasFolders() {
        assertTrue(isCameraFolder("DCIM/Camera/"))
        assertTrue(isCameraFolder("DCIM/100ANDRO/"))
        assertFalse(isCameraFolder("DCIM/Screenshots/"))
        assertFalse(isCameraFolder("Pictures/Messenger/"))
        val folders = phoneFolders(listOf(photo(1), photo(2), photo(3, path = "Pictures/Messenger/")))
        assertEquals(listOf("Camera" to 2, "Messenger" to 1), folders.map { it.name to it.photos })
    }

    @Test
    fun asksAboutAFewAtATime() {
        val all = (1L..45L).map { photo(it) }
        assertEquals(listOf(20, 20, 5), batches(all).map { it.size }.toList())
        assertEquals(all, batches(all).flatten().toList())
        // Large ones in smaller groups, one larger than the limit on its own.
        val large = listOf(photo(1, size = 60), photo(2, size = 60), photo(3, size = 500), photo(4, size = 10), photo(5, size = 10))
        assertEquals(listOf(listOf(1L), listOf(2L), listOf(3L), listOf(4L, 5L)), batches(large, bytes = 100).map { b -> b.map { it.id } }.toList())
        assertEquals(0, batches(emptyList()).count())
    }

    @Test
    fun saysWhenAPhotoWasTakenByThisDevicesClock() {
        assertEquals("2026-07-12T12:39:10", takenText(1783852750000, ZoneId.of("Europe/Berlin")))
        assertNull(takenText(null))
    }
}
