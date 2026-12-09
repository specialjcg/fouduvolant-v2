module CourtPickerTest exposing (suite)

import Expect
import Html.Attributes
import Test exposing (Test, describe, test)
import Test.Html.Event as Event
import Test.Html.Query as Query
import Test.Html.Selector as Selector
import Types exposing (Msg(..))
import View.Board exposing (courtPicker)


eightCourts : List ( Int, String )
eightCourts =
    List.map (\n -> ( n, "court-" ++ String.fromInt n )) (List.range 1 8)


suite : Test
suite =
    describe "courtPicker"
        [ test "offers every free court in a single select" <|
            \_ ->
                courtPicker "▶ Lancer sur…" (StartMatch "m1") eightCourts
                    |> Query.fromHtml
                    |> Query.has [ Selector.tag "select" ]
        , test "lists one option per free court after the prompt" <|
            \_ ->
                courtPicker "▶ Lancer sur…" (StartMatch "m1") eightCourts
                    |> Query.fromHtml
                    |> Query.findAll [ Selector.tag "option" ]
                    |> Query.count (Expect.equal 9)
        , test "renders no button per court" <|
            \_ ->
                courtPicker "▶ Lancer sur…" (StartMatch "m1") eightCourts
                    |> Query.fromHtml
                    |> Query.findAll [ Selector.tag "button" ]
                    |> Query.count (Expect.equal 0)
        , test "picking a court sends the message for that court" <|
            \_ ->
                courtPicker "▶ Lancer sur…" (StartMatch "m1") eightCourts
                    |> Query.fromHtml
                    |> Event.simulate (Event.input "court-3")
                    |> Event.expect (StartMatch "m1" "court-3")
        , test "names each court by its number" <|
            \_ ->
                courtPicker "▶ Lancer sur…" (StartMatch "m1") eightCourts
                    |> Query.fromHtml
                    |> Query.find [ Selector.attribute (Html.Attributes.value "court-3") ]
                    |> Query.has [ Selector.text "T3" ]
        ]
