module View.List exposing (dayLabel, newTournamentForm, tournamentRow, viewList, visibleTournaments)

import Dict exposing (Dict)
import Html exposing (..)
import Html.Attributes exposing (class, disabled, placeholder, type_, value)
import Html.Events exposing (on, onClick, onInput, onSubmit, preventDefaultOn)
import Json.Decode as D
import Time
import Helpers exposing (..)
import Types exposing (..)


viewList : Model -> Html Msg
viewList model =
    div []
        [ div [ class "panel" ]
            [ h2 [] [ text "Nouveau tournoi" ]
            , newTournamentForm model.newName
            ]
        , div [ class "panel" ]
            [ h2 [] [ text "Tournois" ]
            , input
                [ type_ "search"
                , placeholder "🔍 Rechercher un tournoi"
                , value model.listSearch
                , onInput SetListSearch
                , Html.Attributes.style "margin-top" ".6rem"
                ]
                []
            , case visibleTournaments model.listSearch model.tournaments of
                [] ->
                    p [ class "muted" ] [ text "Aucun tournoi." ]

                visible ->
                    div [] (List.map (tournamentRow model.zone) visible)
            ]
        ]


{-| Newest first, filtered by a search on the name that ignores case and accents. -}
visibleTournaments : String -> List Summary -> List Summary
visibleTournaments search tournaments =
    let
        wanted =
            searchKey search
    in
    tournaments
        |> List.filter (\t -> String.contains wanted (searchKey t.name))
        |> List.sortBy (\t -> negate t.createdAt)


searchKey : String -> String
searchKey raw =
    raw |> String.trim |> String.toLower |> String.map withoutAccent


withoutAccent : Char -> Char
withoutAccent letter =
    Dict.get letter accentFree |> Maybe.withDefault letter


accentFree : Dict Char Char
accentFree =
    [ ( "àâä", 'a' ), ( "éèêë", 'e' ), ( "îï", 'i' ), ( "ôö", 'o' ), ( "ùûü", 'u' ), ( "ç", 'c' ), ( "ÿ", 'y' ) ]
        |> List.concatMap (\( accented, plain ) -> List.map (\letter -> ( letter, plain )) (String.toList accented))
        |> Dict.fromList


{-| Creation day as dd/mm/yyyy, from seconds since the epoch. -}
dayLabel : Time.Zone -> Int -> String
dayLabel zone seconds =
    let
        moment =
            Time.millisToPosix (seconds * 1000)

        twoDigits =
            String.fromInt >> String.padLeft 2 '0'
    in
    twoDigits (Time.toDay zone moment)
        ++ "/"
        ++ twoDigits (monthNumber (Time.toMonth zone moment))
        ++ "/"
        ++ String.fromInt (Time.toYear zone moment)


monthNumber : Time.Month -> Int
monthNumber month =
    case month of
        Time.Jan ->
            1

        Time.Feb ->
            2

        Time.Mar ->
            3

        Time.Apr ->
            4

        Time.May ->
            5

        Time.Jun ->
            6

        Time.Jul ->
            7

        Time.Aug ->
            8

        Time.Sep ->
            9

        Time.Oct ->
            10

        Time.Nov ->
            11

        Time.Dec ->
            12


tournamentRow : Time.Zone -> Summary -> Html Msg
tournamentRow zone t =
    div [ class "match row", Html.Attributes.style "justify-content" "space-between" ]
        [ div [ class "row" ]
            [ a [ onClick (OpenT t.id) ] [ text t.name ]
            , span [ class "pill" ] [ text (phaseLabel t.phase) ]
            , span [ class "muted" ] [ text (dayLabel zone t.createdAt) ]
            ]
        , button [ class "secondary", onClick (AskDanger (DeleteTournamentDanger t)), Html.Attributes.title "Supprimer ce tournoi" ] [ text "✕" ]
        ]


newTournamentForm : String -> Html Msg
newTournamentForm newName =
    Html.form [ class "row", onSubmit CreateTournament ]
        [ input [ placeholder "Nom du tournoi", value newName, onInput SetNewName ] []
        , button [] [ text "Créer" ]
        ]
